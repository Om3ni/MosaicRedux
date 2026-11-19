//! This machine's own IPv4 addresses on its local network: the addresses a player on the same
//! network connects to (the Server panel's "local connect"). Read from Windows' adapter table
//! (`GetAdaptersAddresses`): adapters that are up, aren't loopback, and have a default gateway,
//! so a host-only or disconnected adapter isn't offered as a way in. Nothing leaves the machine.

use std::net::Ipv4Addr;

use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses,
    IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

use crate::error::{Error, Result};

/// `IfOperStatusUp` (`ifdef.h`): the adapter can pass packets.
const OPER_STATUS_UP: i32 = 1;
/// `IF_TYPE_SOFTWARE_LOOPBACK` (`ipifcons.h`).
const LOOPBACK: u32 = 24;
/// Tries at sizing the table: it can grow between the asking and the reading.
const TRIES: usize = 3;

/// The local IPv4 addresses, in the order Windows lists its adapters.
pub fn local_ipv4() -> Result<Vec<Ipv4Addr>> {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER | GAA_FLAG_INCLUDE_GATEWAYS;
    let mut size: u32 = 16 * 1024;
    for _ in 0..TRIES {
        // u64 words keep the table's alignment for the structures Windows writes into it.
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let table = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: `buffer` holds at least `size` bytes, aligned for the table, and outlives the
        // walk below, which only follows the table's own links inside it.
        let result = unsafe { GetAdaptersAddresses(u32::from(AF_INET), flags, std::ptr::null(), table, &mut size) };
        if result == ERROR_BUFFER_OVERFLOW {
            continue;
        }
        if result != NO_ERROR {
            return Err(Error::os("GetAdaptersAddresses", result));
        }
        let mut found = Vec::new();
        let mut adapter = table.cast_const();
        // SAFETY: each pointer is either null or one Windows wrote into `buffer` above.
        while let Some(this) = unsafe { adapter.as_ref() } {
            if this.OperStatus == OPER_STATUS_UP && this.IfType != LOOPBACK && !this.FirstGatewayAddress.is_null() {
                let mut unicast = this.FirstUnicastAddress.cast_const();
                // SAFETY: as above, a list inside `buffer`.
                while let Some(address) = unsafe { unicast.as_ref() } {
                    let socket = address.Address.lpSockaddr.cast_const();
                    // SAFETY: an IPv4 table (AF_INET asked for), so each address is a SOCKADDR_IN.
                    if let Some(ipv4) = unsafe { socket.cast::<SOCKADDR_IN>().as_ref() } {
                        // SAFETY: reading the union's plain 32-bit address, in network order.
                        let raw = unsafe { ipv4.sin_addr.S_un.S_addr };
                        found.push(Ipv4Addr::from(u32::from_be(raw)));
                    }
                    unicast = address.Next.cast_const();
                }
            }
            adapter = this.Next.cast_const();
        }
        return Ok(found);
    }
    Err(Error::os("GetAdaptersAddresses", ERROR_BUFFER_OVERFLOW))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_machine_s_addresses_are_read_and_none_is_loopback() {
        let found = local_ipv4().expect("the adapter table reads");
        assert!(found.iter().all(|address| !address.is_loopback()), "{found:?}");
    }
}
