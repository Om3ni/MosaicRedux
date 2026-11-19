//! The beacon: this machine's public IPv4 address, for the Server panel's "public connect".
//! It asks one outside service, `api.ipify.org`, which answers with the caller's address and
//! nothing else, by a plain HTTP request that carries nothing about the user (no cookies, no
//! identifying headers). Only when the user presses the panel's button (`conan-dev-workflow.md`
//! decision 22; A5 decisions, 2026-11-19), never on a clock, never kept or journaled. No HTTP
//! library: one request over a socket, bounded in time and size.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::error::{Code, Error, Result};

const HOST: &str = "api.ipify.org";
const PATIENCE: Duration = Duration::from_secs(5);
/// The most of an answer read: a status line, a few headers and an address.
const MOST: u64 = 8 * 1024;

/// Asks the service for this machine's public address.
pub fn public_ipv4() -> Result<Ipv4Addr> {
    let failed = |doing: &str, error: std::io::Error| Error::new(Code::OsCall, format!("Can't {doing} {HOST}: {error}")).with("host", HOST).with_os_error(&error);
    let address = (HOST, 80).to_socket_addrs().map_err(|error| failed("find", error))?.next()
        .ok_or_else(|| Error::new(Code::OsCall, format!("{HOST} has no address")).with("host", HOST))?;
    let mut stream = TcpStream::connect_timeout(&address, PATIENCE).map_err(|error| failed("reach", error))?;
    stream.set_read_timeout(Some(PATIENCE)).map_err(|error| failed("wait for", error))?;
    stream.set_write_timeout(Some(PATIENCE)).map_err(|error| failed("write to", error))?;
    let request = format!("GET / HTTP/1.1\r\nHost: {HOST}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).map_err(|error| failed("ask", error))?;
    let mut answer = String::new();
    stream.take(MOST).read_to_string(&mut answer).map_err(|error| failed("read the answer of", error))?;
    address_in(&answer).ok_or_else(|| Error::new(Code::OsCall, format!("{HOST}'s answer isn't an address")).with("host", HOST))
}

/// The address in an HTTP/1.1 `200` answer's body.
fn address_in(answer: &str) -> Option<Ipv4Addr> {
    let (head, body) = answer.split_once("\r\n\r\n")?;
    let status = head.lines().next()?;
    if !status.starts_with("HTTP/1.1 200") && !status.starts_with("HTTP/1.0 200") {
        return None;
    }
    body.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_200_answer_with_an_address_is_one() {
        assert_eq!(address_in("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\n203.0.113.7"), Some(Ipv4Addr::new(203, 0, 113, 7)));
        assert_eq!(address_in("HTTP/1.1 503 Service Unavailable\r\n\r\n203.0.113.7"), None);
        assert_eq!(address_in("HTTP/1.1 200 OK\r\n\r\n<html>"), None);
        assert_eq!(address_in("garbage"), None);
    }
}
