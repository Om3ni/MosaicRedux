//! The roll call: who is on the server now, by Steam's server query (A2S_PLAYER) on its query
//! port (`docs/evidence/conan-server-stats-2026-11-19.md` §4: Conan answers it; names in it are
//! *verify* until a player has joined a test run). Read only: a question to the server's own
//! port on this machine, which starts, stops and changes nothing. Names are player data: they're
//! shown, never journaled or logged (`CLAUDE.md` §8).
//!
//! The protocol is Valve's documented one ("Server queries"): `FF FF FF FF 'U' <challenge>`,
//! first with `FF FF FF FF` to be given a challenge (`'A'`), then answered with `'D'`.

use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::time::Duration;

use crate::error::{Code, Error, Result};

const HEADER: [u8; 4] = [0xFF; 4];
/// How long one answer is waited for. The server is on this machine and answers in
/// milliseconds; a server that doesn't answer leaves the list unknown, never empty.
const PATIENCE: Duration = Duration::from_millis(300);

/// One player, as the server lists them.
#[derive(Debug, Clone, PartialEq)]
pub struct Aboard {
    pub name: String,
    /// How long they've been connected, in seconds, as the server counts it.
    pub seconds: f32,
}

/// Asks the server on `query_port` (this machine) who is connected.
pub fn ask(query_port: u16) -> Result<Vec<Aboard>> {
    let failed = |doing: &str, error: std::io::Error| Error::new(Code::OsCall, format!("The server query couldn't {doing}: {error}")).with_os_error(&error);
    let socket = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).map_err(|error| failed("open a socket", error))?;
    socket.set_read_timeout(Some(PATIENCE)).map_err(|error| failed("set its patience", error))?;
    socket.connect(SocketAddrV4::new(Ipv4Addr::LOCALHOST, query_port)).map_err(|error| failed("reach the query port", error))?;
    let mut answer = exchange(&socket, &request(&HEADER)).map_err(|error| failed("hear an answer", error))?;
    if answer.first() == Some(&b'A') && answer.len() >= 5 {
        answer = exchange(&socket, &request(&answer[1..5])).map_err(|error| failed("hear an answer", error))?;
    }
    players(&answer).ok_or_else(|| Error::new(Code::OsCall, "The server's answer to the query isn't a player list"))
}

fn request(challenge: &[u8]) -> Vec<u8> {
    let mut packet = HEADER.to_vec();
    packet.push(b'U');
    packet.extend_from_slice(challenge);
    packet
}

/// Sends `packet` and returns the answer after its header.
fn exchange(socket: &UdpSocket, packet: &[u8]) -> std::io::Result<Vec<u8>> {
    socket.send(packet)?;
    let mut buffer = vec![0u8; 65_535];
    let size = socket.recv(&mut buffer)?;
    buffer.truncate(size);
    if !buffer.starts_with(&HEADER) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "not a single-packet answer"));
    }
    Ok(buffer.split_off(HEADER.len()))
}

/// An `'D'` answer: a count, then each player's index, name, score and seconds connected.
fn players(answer: &[u8]) -> Option<Vec<Aboard>> {
    if answer.first() != Some(&b'D') {
        return None;
    }
    let count = *answer.get(1)?;
    let mut at = 2;
    let mut found = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        at += 1; // its index
        let end = at + answer.get(at..)?.iter().position(|&byte| byte == 0)?;
        let name = String::from_utf8_lossy(&answer[at..end]).into_owned();
        at = end + 1;
        let seconds = f32::from_le_bytes(answer.get(at + 4..at + 8)?.try_into().ok()?);
        at += 8;
        found.push(Aboard { name, seconds });
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(players: &[(&str, f32)]) -> Vec<u8> {
        let mut bytes = vec![b'D', players.len() as u8];
        for (index, (name, seconds)) in players.iter().enumerate() {
            bytes.push(index as u8);
            bytes.extend_from_slice(name.as_bytes());
            bytes.push(0);
            bytes.extend_from_slice(&0i32.to_le_bytes());
            bytes.extend_from_slice(&seconds.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn a_player_list_is_read_with_each_name_and_time() {
        let read = players(&answer(&[("Conan", 61.5), ("Valeria", 3.0)])).expect("a list");
        assert_eq!(read, vec![Aboard { name: "Conan".into(), seconds: 61.5 }, Aboard { name: "Valeria".into(), seconds: 3.0 }]);
        assert_eq!(players(&answer(&[])), Some(Vec::new()), "nobody on: an empty list, as the live run answered");
    }

    #[test]
    fn a_cut_or_foreign_answer_is_no_list_never_an_empty_one() {
        let whole = answer(&[("Conan", 61.5)]);
        for cut in [1, 4, whole.len() - 2] {
            assert_eq!(players(&whole[..cut]), None, "cut at {cut}");
        }
        assert_eq!(players(b"I\x11Vivarium-Dev\x00"), None);
    }

    #[test]
    fn a_port_nobody_answers_on_is_an_error() {
        let socket = UdpSocket::bind("127.0.0.1:0").expect("a free port");
        let port = socket.local_addr().expect("its address").port();
        drop(socket);
        assert!(ask(port).is_err());
    }
}
