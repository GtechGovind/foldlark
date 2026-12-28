//! Finds Windows PCs that have "Nearby sharing" on. Windows answers this question by itself.
//!
//! Source: Microsoft's open specification [MS-CDP], sections 2.2.2.1 (header) and 2.2.2.2 (presence).

use std::{
    net::{SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

use crate::{files::Code, quick::clean};

pub const PORT: u16 = 5050;
const HEAD: usize = 42;
/// Nobody has so many PCs at home.
const MOST: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pc {
    pub id: String,
    pub name: String,
}

/// Asks `to`, which may be everybody on the network, and collects answers for some time.
pub fn ask(socket: &UdpSocket, to: SocketAddr, time: Duration) -> Result<Vec<Pc>, Code> {
    const NO: Code = "no_network";
    socket.send_to(&question(), to).map_err(|_| NO)?;
    let end = Instant::now() + time;
    let mut found: Vec<Pc> = Vec::new();
    let mut answer = [0; 1500];
    while let Some(left) = end.checked_duration_since(Instant::now()).filter(|left| !left.is_zero()) {
        socket.set_read_timeout(Some(left)).map_err(|_| NO)?;
        // Windows reports here when nobody listens. That is no reason to stop.
        let Ok((size, _)) = socket.recv_from(&mut answer) else { continue };
        if let Some(pc) = read(&answer[..size])
            && found.len() < MOST
            && !found.contains(&pc)
        {
            found.push(pc);
        }
    }
    Ok(found)
}

/// "Who is there?"
fn question() -> [u8; HEAD + 1] {
    let mut message = [0; HEAD + 1];
    // The mark of the protocol, the length, version 3 and the kind "discovery". Then one part of one.
    message[..6].copy_from_slice(&[0x30, 0x30, 0, HEAD as u8 + 1, 3, 1]);
    message[23] = 1;
    message
}

/// `None` for everything that is not an answer of a Windows PC.
fn read(answer: &[u8]) -> Option<Pc> {
    let number = |at: usize| Some(u16::from_be_bytes(answer.get(at..at + 2)?.try_into().ok()?));
    let is_answer = answer.starts_with(&[0x30, 0x30]) && answer.get(5) == Some(&1) && answer.get(HEAD) == Some(&1);
    if !is_answer || usize::from(number(2)?) > answer.len() {
        return None;
    }
    // Windows on a desktop or laptop. Others there cannot take files.
    if !matches!(number(HEAD + 3)?, 9 | 11 | 14 | 15) {
        return None;
    }
    let start = HEAD + 7;
    let end = start + usize::from(number(HEAD + 5)?);
    let name = clean(std::str::from_utf8(answer.get(start..end)?).ok()?);
    // A zero ends the name. Then come four bytes of salt and the hash that stands for the PC.
    let hash = answer.get(end + 5..end + 37)?;
    let id = hash.iter().take(8).map(|byte| format!("{byte:02x}")).collect();
    (!name.is_empty()).then_some(Pc { id, name })
}

#[cfg(test)]
#[path = "../../tests/unit/network/presence.rs"]
mod tests;
