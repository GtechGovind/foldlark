//! UKEY2: both devices agree on keys, and on the code that both screens show.
//!
//! Source: google/ukey2 (Apache 2.0), README.md and proto/ukey.proto, and google/securemessage (Apache 2.0),
//! proto/securemessage.proto.

use super::{
    proto::{Message, Out},
    wire::Wire,
};
use crate::{
    crypto::{KeyPair, hkdf, random, same, sha256, sha512},
    files::Code,
};

const ALERT: u64 = 1;
const CLIENT_INIT: u64 = 2;
const SERVER_INIT: u64 = 3;
const CLIENT_FINISH: u64 = 4;
/// P-256 with SHA-512, the only way both sides have to know.
const CIPHER: u64 = 100;
const NEXT: &str = "AES_256_CBC-HMAC_SHA256";
const LARGEST: usize = 64 * 1024;
const BAD: Code = "handshake_failed";

/// What both sides know after the handshake, and nobody else.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub struct Secrets {
    /// The keys for everything after this are made from it.
    pub next: [u8; 32],
    /// Four digits for the user to compare.
    pub code: String,
    /// With this the two devices can know each other again.
    pub pair: [u8; 32],
    /// Different for every connection, so what is proved with it counts only here.
    pub here: [u8; 32],
}

/// The side that sends files.
pub fn client(wire: &mut Wire) -> Result<Secrets, Code> {
    let keys = KeyPair::new()?;
    let finish = message(CLIENT_FINISH, Out::new().bytes(1, public_key(&keys.public)));
    // The key is promised now and shown later. So nobody in the middle can look for one with the same code.
    let promise = Out::new().number(1, CIPHER).bytes(2, sha512(&finish)?);
    let init = Out::new().number(1, 1).bytes(2, random::<32>()?).bytes(3, promise).bytes(4, NEXT);
    let init = message(CLIENT_INIT, init);
    wire.write(&init)?;

    let answer = wire.read(LARGEST)?;
    let server = body(&answer, SERVER_INIT)?;
    let server = Message::read(server).ok_or(BAD)?;
    let is_right = server.number(1) == Some(1)
        && server.bytes(2).is_some_and(|random| random.len() == 32)
        && server.number(3) == Some(CIPHER);
    if !is_right {
        return Err(BAD);
    }
    let point = point(server.bytes(4).ok_or(BAD)?).ok_or(BAD)?;
    let secret = keys.agree(&point)?;
    wire.write(&finish)?;
    secrets(&secret, &init, &answer)
}

/// The side that receives files.
pub fn server(wire: &mut Wire) -> Result<Secrets, Code> {
    let init = wire.read(LARGEST)?;
    let result = answer(wire, &init);
    if result.is_err() {
        // Says why the connection ends. 200 is an error inside, which gives nothing away.
        let _ = wire.write(&message(ALERT, Out::new().number(1, 200)));
    }
    result
}

fn answer(wire: &mut Wire, init: &[u8]) -> Result<Secrets, Code> {
    let client = Message::read(body(init, CLIENT_INIT)?).ok_or(BAD)?;
    let promise = client.every(3).filter_map(Message::read).find(|promise| promise.number(1) == Some(CIPHER));
    let promise = promise.and_then(|promise| promise.bytes(2)).ok_or(BAD)?;
    let is_right = client.number(1) == Some(1)
        && client.bytes(2).is_some_and(|random| random.len() == 32)
        && client.text(4) == Some(NEXT);
    if !is_right {
        return Err(BAD);
    }
    let keys = KeyPair::new()?;
    let ours = Out::new().number(1, 1).bytes(2, random::<32>()?).number(3, CIPHER);
    let ours = message(SERVER_INIT, ours.bytes(4, public_key(&keys.public)));
    wire.write(&ours)?;

    let finish = wire.read(LARGEST)?;
    if !same(&sha512(&finish)?, promise) {
        return Err(BAD);
    }
    let finish = Message::read(body(&finish, CLIENT_FINISH)?).ok_or(BAD)?;
    let point = point(finish.bytes(1).ok_or(BAD)?).ok_or(BAD)?;
    secrets(&keys.agree(&point)?, init, &ours)
}

fn message(kind: u64, body: Out) -> Vec<u8> {
    Out::new().number(1, kind).bytes(2, body).done()
}

fn body(message: &[u8], kind: u64) -> Result<&[u8], Code> {
    let message = Message::read(message).filter(|message| message.number(1) == Some(kind)).ok_or(BAD)?;
    message.bytes(2).ok_or(BAD)
}

fn secrets(agreed: &[u8; 32], first: &[u8], second: &[u8]) -> Result<Secrets, Code> {
    let (secret, all) = (sha256(agreed)?, [first, second].concat());
    let made = |purpose: &[u8]| hkdf(&secret, purpose, &all);
    Ok(Secrets {
        next: made(b"UKEY2 v1 next")?,
        code: code(&made(b"UKEY2 v1 auth")?),
        // Ours, and not of Quick Share.
        pair: made(b"Undofold pair")?,
        here: made(b"Undofold here")?,
    })
}

/// The four digits, from the secret that both sides have.
/// Source: google/nearby, sharing/nearby_sharing_service_impl and its `ToFourDigitString`.
fn code(secret: &[u8; 32]) -> String {
    let (mut sum, mut factor) = (0_i32, 1_i32);
    for byte in secret {
        sum = (sum + i32::from(byte.cast_signed()) * factor) % 9973;
        factor = factor * 31 % 9973;
    }
    format!("{:04}", sum.abs())
}

/// Numbers are signed there, so a zero comes first when the highest bit is set.
fn public_key(point: &[u8; 64]) -> Out {
    let signed = |number: &[u8]| {
        let start = number.iter().position(|byte| *byte != 0).unwrap_or(number.len() - 1);
        let number = &number[start..];
        if number[0] < 128 { number.to_vec() } else { [&[0], number].concat() }
    };
    let point = Out::new().bytes(1, signed(&point[..32])).bytes(2, signed(&point[32..]));
    Out::new().number(1, 1).bytes(2, point)
}

fn point(key: &[u8]) -> Option<[u8; 64]> {
    let key = Message::read(key).filter(|key| key.number(1) == Some(1))?.message(2)?;
    let mut point = [0; 64];
    for (field, to) in [(1, 32), (2, 64)] {
        let number = key.bytes(field).filter(|number| !number.is_empty())?;
        let number = if number.len() == 33 && number[0] == 0 { &number[1..] } else { number };
        if number.len() > 32 {
            return None;
        }
        point[to - number.len()..to].copy_from_slice(number);
    }
    Some(point)
}

#[cfg(test)]
#[path = "../../tests/unit/quick/handshake.rs"]
mod tests;
