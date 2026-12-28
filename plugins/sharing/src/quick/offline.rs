//! The messages that carry a connection between two devices.
//!
//! Source: google/nearby (Apache 2.0), connections/implementation/proto/offline_wire_formats.proto.

use super::proto::{Message, Out};

/// How often each side shows that it is still there, and how long it may be silent.
pub const ALIVE_EACH: u64 = 5_000;
pub const ALIVE_LIMIT: u64 = 30_000;

const REQUEST: u64 = 1;
const RESPONSE: u64 = 2;
const PAYLOAD: u64 = 3;
const KEEP_ALIVE: u64 = 5;
const DISCONNECTION: u64 = 6;

const WIFI: u64 = 5;
const WINDOWS: u64 = 3;
const LAST: u64 = 1;

#[derive(Debug, PartialEq, Eq)]
pub enum Offline {
    /// The other device says who it is. Holds its description, see `name.rs`.
    Request(Vec<u8>),
    /// Whether the connection may go on.
    Response(bool),
    Chunk(Chunk),
    /// The other side gives up a payload.
    GivenUp,
    KeepAlive {
        answer: bool,
        number: u64,
    },
    Disconnection {
        wants_answer: bool,
    },
    /// Something we do not need, such as an offer to change to another radio.
    Other,
}

/// Some bytes of a message or a file.
#[derive(Debug, PartialEq, Eq)]
pub struct Chunk {
    pub payload: u64,
    pub is_file: bool,
    pub total: u64,
    pub offset: u64,
    pub last: bool,
    pub body: Vec<u8>,
}

impl Offline {
    /// `None` when it is broken, which ends the connection.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let frame = Message::read(bytes)?.message(2)?;
        Some(match frame.number(1)? {
            REQUEST => Self::Request(frame.message(2)?.bytes(6)?.into()),
            RESPONSE => {
                let response = frame.message(3)?;
                Self::Response(response.number(3).map_or(response.number(1) == Some(0), |answer| answer == 1))
            }
            PAYLOAD => return payload(&frame.message(4)?),
            KEEP_ALIVE => {
                let alive = frame.message(6).unwrap_or_default();
                Self::KeepAlive { answer: alive.number(1) == Some(1), number: alive.number(2).unwrap_or(0) }
            }
            DISCONNECTION => {
                let end = frame.message(7).unwrap_or_default();
                Self::Disconnection { wants_answer: end.number(1) == Some(1) && end.number(2) != Some(1) }
            }
            _ => Self::Other,
        })
    }
}

fn payload(payload: &Message) -> Option<Offline> {
    match payload.number(1)? {
        1 => {
            let (head, chunk) = (payload.message(2)?, payload.message(3)?);
            let kind = head.number(2)?;
            if !(1..=2).contains(&kind) {
                return Some(Offline::Other);
            }
            Some(Offline::Chunk(Chunk {
                payload: head.number(1)?,
                is_file: kind == 2,
                total: head.number(3).filter(|total| *total <= i64::MAX as u64)?,
                offset: chunk.number(2).unwrap_or(0),
                last: chunk.number(1).unwrap_or(0) & LAST != 0,
                body: chunk.bytes(3).unwrap_or_default().into(),
            }))
        }
        2 => Some(Offline::GivenUp),
        _ => Some(Offline::Other),
    }
}

fn frame(kind: u64, field: u64, body: Out) -> Vec<u8> {
    Out::new().number(1, 1).bytes(2, Out::new().number(1, kind).bytes(field, body)).done()
}

/// Asks for a connection. The first message of the one who sends files.
pub fn request(id: &str, name: &str, description: &[u8], nonce: u32) -> Vec<u8> {
    let body = Out::new().bytes(1, id).bytes(2, name).number(4, nonce.into()).number(5, WIFI).bytes(6, description);
    frame(REQUEST, 2, body.number(8, ALIVE_EACH).number(9, ALIVE_LIMIT))
}

pub fn response(accept: bool) -> Vec<u8> {
    let system = Out::new().number(1, WINDOWS);
    let body = Out::new().number(1, if accept { 0 } else { 13 }).number(3, if accept { 1 } else { 2 });
    frame(RESPONSE, 3, body.bytes(4, system).number(5, 0))
}

pub fn chunk(chunk: &Chunk) -> Vec<u8> {
    let head = Out::new().number(1, chunk.payload).number(2, if chunk.is_file { 2 } else { 1 });
    let part = Out::new().number(1, if chunk.last { LAST } else { 0 }).number(2, chunk.offset);
    let part = part.bytes(3, &chunk.body);
    frame(PAYLOAD, 4, Out::new().number(1, 1).bytes(2, head.number(3, chunk.total).number(4, 0)).bytes(3, part))
}

pub fn keep_alive(answer: bool, number: u64) -> Vec<u8> {
    frame(KEEP_ALIVE, 6, Out::new().number(1, answer.into()).number(2, number))
}

pub fn disconnection(answer: bool) -> Vec<u8> {
    let body = if answer { Out::new().number(1, 1).number(2, 1) } else { Out::new() };
    frame(DISCONNECTION, 7, body)
}

#[cfg(test)]
#[path = "../../tests/unit/quick/offline.rs"]
mod tests;
