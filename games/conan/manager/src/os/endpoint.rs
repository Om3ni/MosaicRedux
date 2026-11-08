//! Network endpoints and the process that owns each: every UDP endpoint and every listening
//! TCP endpoint, IPv4 and IPv6, from the system's own tables.

use std::mem::{offset_of, size_of};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::ptr;

use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID,
    MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, MIB_UDP6ROW_OWNER_PID, MIB_UDP6TABLE_OWNER_PID,
    MIB_UDPROW_OWNER_PID, MIB_UDPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER, UDP_TABLE_OWNER_PID,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};

use crate::error::{Code, Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Protocol {
    Udp,
    Tcp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Endpoint {
    pub protocol: Protocol,
    pub address: IpAddr,
    pub port: u16,
}

/// Every UDP endpoint and listening TCP endpoint the process owns, sorted.
pub fn owned_by(pid: u32) -> Result<Vec<Endpoint>> {
    let mut mine: Vec<Endpoint> = every()?.into_iter().filter(|(owner, _)| *owner == pid).map(|(_, endpoint)| endpoint).collect();
    mine.sort();
    Ok(mine)
}

/// Every UDP endpoint and listening TCP endpoint on the machine, with the PID that owns it.
pub fn every() -> Result<Vec<(u32, Endpoint)>> {
    // SAFETY (each fetch): the buffer pointer and size come from `table`, which sizes them.
    let udp4 = table("GetExtendedUdpTable", |buffer, size| unsafe {
        GetExtendedUdpTable(buffer, size, 0, u32::from(AF_INET), UDP_TABLE_OWNER_PID, 0)
    })?;
    let udp6 = table("GetExtendedUdpTable", |buffer, size| unsafe {
        GetExtendedUdpTable(buffer, size, 0, u32::from(AF_INET6), UDP_TABLE_OWNER_PID, 0)
    })?;
    let tcp4 = table("GetExtendedTcpTable", |buffer, size| unsafe {
        GetExtendedTcpTable(buffer, size, 0, u32::from(AF_INET), TCP_TABLE_OWNER_PID_LISTENER, 0)
    })?;
    let tcp6 = table("GetExtendedTcpTable", |buffer, size| unsafe {
        GetExtendedTcpTable(buffer, size, 0, u32::from(AF_INET6), TCP_TABLE_OWNER_PID_LISTENER, 0)
    })?;
    let mut endpoints = Vec::new();
    for row in rows::<MIB_UDPROW_OWNER_PID>(&udp4, offset_of!(MIB_UDPTABLE_OWNER_PID, table))? {
        endpoints.push((row.dwOwningPid, Protocol::Udp, v4(row.dwLocalAddr), row.dwLocalPort));
    }
    for row in rows::<MIB_UDP6ROW_OWNER_PID>(&udp6, offset_of!(MIB_UDP6TABLE_OWNER_PID, table))? {
        endpoints.push((row.dwOwningPid, Protocol::Udp, v6(row.ucLocalAddr), row.dwLocalPort));
    }
    for row in rows::<MIB_TCPROW_OWNER_PID>(&tcp4, offset_of!(MIB_TCPTABLE_OWNER_PID, table))? {
        endpoints.push((row.dwOwningPid, Protocol::Tcp, v4(row.dwLocalAddr), row.dwLocalPort));
    }
    for row in rows::<MIB_TCP6ROW_OWNER_PID>(&tcp6, offset_of!(MIB_TCP6TABLE_OWNER_PID, table))? {
        endpoints.push((row.dwOwningPid, Protocol::Tcp, v6(row.ucLocalAddr), row.dwLocalPort));
    }
    Ok(endpoints.into_iter().map(|(owner, protocol, address, field)| (owner, Endpoint { protocol, address, port: port(field) })).collect())
}

/// Fetches one table. The table can grow between the size query and the read, so it asks
/// again; a handful of attempts is plenty, and running out is reported, not hidden.
fn table(call: &'static str, fetch: impl Fn(*mut core::ffi::c_void, *mut u32) -> u32) -> Result<Vec<u8>> {
    let mut buffer: Vec<u8> = Vec::new();
    for _ in 0..8 {
        let mut size = buffer.len() as u32;
        let pointer = if buffer.is_empty() { ptr::null_mut() } else { buffer.as_mut_ptr().cast() };
        match fetch(pointer, &mut size) {
            NO_ERROR => return Ok(buffer),
            ERROR_INSUFFICIENT_BUFFER => buffer = vec![0u8; size as usize],
            error => return Err(Error::os(call, error)),
        }
    }
    Err(Error::os(call, ERROR_INSUFFICIENT_BUFFER).with("attempts", 8))
}

/// The rows of a table: a `u32` count, then the rows starting at `offset`.
fn rows<Row: Copy>(table: &[u8], offset: usize) -> Result<Vec<Row>> {
    let malformed = || Error::new(Code::OsCall, "Windows returned a malformed endpoint table").with("bytes", table.len());
    let count = match table.get(..4) {
        Some(bytes) => u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize,
        None => return Err(malformed()),
    };
    if offset + count * size_of::<Row>() > table.len() {
        return Err(malformed().with("rows", count));
    }
    Ok((0..count)
        // SAFETY: each row lies inside `table` (checked above); the read tolerates any
        // alignment of the byte buffer.
        .map(|i| unsafe { ptr::read_unaligned(table.as_ptr().add(offset + i * size_of::<Row>()).cast::<Row>()) })
        .collect())
}

/// The tables hold addresses and ports in network byte order.
fn v4(address: u32) -> IpAddr {
    IpAddr::V4(Ipv4Addr::from(address.to_ne_bytes()))
}

fn v6(address: [u8; 16]) -> IpAddr {
    IpAddr::V6(Ipv6Addr::from(address))
}

fn port(field: u32) -> u16 {
    let bytes = field.to_ne_bytes();
    u16::from_be_bytes([bytes[0], bytes[1]])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, UdpSocket};

    #[test]
    fn finds_this_process_s_udp_and_listening_tcp_ports() {
        let udp = UdpSocket::bind("127.0.0.1:0").expect("bind udp");
        let tcp = TcpListener::bind("127.0.0.1:0").expect("bind tcp");
        let mine = owned_by(std::process::id()).expect("endpoints");
        let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let udp_port = udp.local_addr().expect("udp addr").port();
        let tcp_port = tcp.local_addr().expect("tcp addr").port();
        assert!(mine.contains(&Endpoint { protocol: Protocol::Udp, address: loopback, port: udp_port }), "{mine:?}");
        assert!(mine.contains(&Endpoint { protocol: Protocol::Tcp, address: loopback, port: tcp_port }), "{mine:?}");
        let every = every().expect("every endpoint");
        assert!(every.contains(&(std::process::id(), Endpoint { protocol: Protocol::Udp, address: loopback, port: udp_port })));
    }

    #[test]
    fn a_short_table_is_an_error() {
        assert!(rows::<MIB_UDPROW_OWNER_PID>(&[1, 0, 0, 0], 4).is_err());
        assert!(rows::<MIB_UDPROW_OWNER_PID>(&[0, 0], 4).is_err());
    }
}
