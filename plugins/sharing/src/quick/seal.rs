//! Encrypts and signs each message of a connection.
//!
//! Source: google/ukey2 (Apache 2.0), src/main/java/com/google/security/cryptauth/lib/securegcm (D2DConnectionContextV1),
//! and google/securemessage (Apache 2.0).

use super::proto::{Message, Out};
use crate::{
    crypto::{decrypt, encrypt, hkdf, hmac, random, same, sha256},
    files::Code,
};

/// SHA-256 of "D2D", which both sides know.
const SALT: [u8; 32] = [
    0x82, 0xAA, 0x55, 0xA0, 0xD3, 0x97, 0xF8, 0x83, 0x46, 0xCA, 0x1C, 0xEE, 0x8D, 0x39, 0x09, 0xB9, 0x5F, 0x13, 0xFA,
    0x7D, 0xEB, 0x1D, 0x4A, 0xB3, 0x83, 0x76, 0xB8, 0x25, 0x6D, 0xA8, 0x55, 0x10,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Started the connection.
    Client,
    Server,
}

/// One direction. Each message has a number, so none can be left out, repeated or sent back.
pub struct Seal {
    cipher: [u8; 32],
    signer: [u8; 32],
    count: u64,
}

impl Seal {
    /// For what `side` sends.
    pub fn new(next: &[u8; 32], side: Side) -> Result<Self, Code> {
        let purpose: &[u8] = if side == Side::Client { b"client" } else { b"server" };
        let key = hkdf(next, &SALT, purpose)?;
        let salt = sha256(b"SecureMessage")?;
        Ok(Self { cipher: hkdf(&key, &salt, b"ENC:2")?, signer: hkdf(&key, &salt, b"SIG:1")?, count: 0 })
    }

    pub fn close(&mut self, message: &[u8]) -> Result<Vec<u8>, Code> {
        self.count += 1;
        let start = random::<16>()?;
        let inside = Out::new().bytes(1, message).number(2, self.count).done();
        let about = Out::new().number(1, 13).number(2, 1);
        let head = Out::new().number(1, 1).number(2, 2).bytes(5, start).bytes(6, about);
        let content = Out::new().bytes(1, head).bytes(2, encrypt(&self.cipher, start, &inside)?).done();
        let signature = hmac(&self.signer, &content)?;
        Ok(Out::new().bytes(1, content).bytes(2, signature).done())
    }

    /// Fails for everything the other side did not send now.
    pub fn open(&mut self, message: &[u8]) -> Result<Vec<u8>, Code> {
        const BAD: Code = "damaged";
        let message = Message::read(message).ok_or(BAD)?;
        let (content, signature) = (message.bytes(1).ok_or(BAD)?, message.bytes(2).ok_or(BAD)?);
        if !same(&hmac(&self.signer, content)?, signature) {
            return Err(BAD);
        }
        let content = Message::read(content).ok_or(BAD)?;
        let start = content.message(1).and_then(|head| head.bytes(5)?.try_into().ok()).ok_or(BAD)?;
        let inside = decrypt(&self.cipher, start, content.bytes(2).ok_or(BAD)?).map_err(|_| BAD)?;
        let inside = Message::read(&inside).ok_or(BAD)?;
        if inside.number(2) != Some(self.count + 1) {
            return Err(BAD);
        }
        self.count += 1;
        Ok(inside.bytes(1).ok_or(BAD)?.into())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/quick/seal.rs"]
mod tests;
