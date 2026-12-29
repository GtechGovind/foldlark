//! Knows a PC again that the user remembered. Only PCs with this app can do that.
//!
//! Each connection gives both sides the same key, and nobody else. When the users have seen the same code on both
//! screens and remember the other PC, both keep that key, and which of the two they were. The next time each side
//! proves that it has the key, and mixes in what only this connection has. So nobody in the middle can pass a proof on,
//! and a PC that is led back to itself does not take itself for the other one.
//!
//! Everything that is sent looks like random bytes and is new each time. A stranger learns neither who is known here
//! nor how many are.

use plugin_api::sharing::{Key, Known, MOST_KNOWN, Met};

use super::{handshake::Secrets, seal::Side};
use crate::{
    crypto::{bytes, hmac, random, same, text},
    files::Code,
};

/// What is shown on the network may be short: it only says where to look.
const TAG: usize = 7;
const PROOF: usize = 16;
/// The name of the text with [`tags`]. Its being there says that this app is there.
pub const TAGS: &str = "u";
const TAGGED: &[u8] = b"on the network";

/// Who of the two made a mark: this PC, or the one it knows.
#[derive(Clone, Copy, PartialEq)]
enum By {
    Us,
    Them,
}

/// What a device with `description` shows, so that others who know it see that it is there.
pub fn tags(known: &[Known], description: &[u8]) -> Result<String, Code> {
    Ok(text(&row(known, TAG, TAGGED, description)?))
}

/// Which known device shows these tags. Somebody could have copied them, so this alone proves nothing.
pub fn recognise(known: &[Known], tags: &str, description: &[u8]) -> Option<String> {
    find(known, &bytes(tags)?, TAG, TAGGED, description)
}

/// What `side` says to prove that it is known.
pub fn proofs(known: &[Known], side: Side, secrets: &Secrets) -> Result<Vec<u8>, Code> {
    row(known, PROOF, purpose(side), &secrets.here)
}

/// Who the other side is, from its proofs.
pub fn meet(known: &[Known], proofs: &[u8], side: Side, secrets: &Secrets) -> Result<Met, Code> {
    if let Some(id) = find(known, proofs, PROOF, purpose(side), &secrets.here) {
        return Ok(Met::Known(id));
    }
    // We were the other one.
    let half = [&secrets.pair[..], &[u8::from(side == Side::Server)]].concat();
    let id = text(&hmac(&half, b"id")?[..9]);
    Ok(Met::New(Known { id, key: Key(text(&half)) }))
}

/// The two sides say different things, so that nobody can send a proof back to where it came from.
fn purpose(side: Side) -> &'static [u8] {
    match side {
        Side::Client => b"client",
        Side::Server => b"server",
    }
}

/// One mark for each known device, and random bytes for the rest.
fn row(known: &[Known], size: usize, purpose: &[u8], about: &[u8]) -> Result<Vec<u8>, Code> {
    let mut row = random::<{ MOST_KNOWN * PROOF }>()?[..MOST_KNOWN * size].to_vec();
    for (place, known) in row.chunks_exact_mut(size).zip(known) {
        place.copy_from_slice(&mark(known, By::Us, purpose, about)?[..size]);
    }
    Ok(row)
}

fn find(known: &[Known], row: &[u8], size: usize, purpose: &[u8], about: &[u8]) -> Option<String> {
    // Nobody sends more, except to keep us busy.
    let row = &row[..row.len().min(MOST_KNOWN * size)];
    let is_in = |known: &&Known| {
        mark(known, By::Them, purpose, about)
            .is_ok_and(|mark| row.chunks_exact(size).any(|one| same(one, &mark[..size])))
    };
    known.iter().find(is_in).map(|known| known.id.clone())
}

fn mark(known: &Known, by: By, purpose: &[u8], about: &[u8]) -> Result<[u8; 32], Code> {
    let half = bytes(&known.key.0).filter(|half| half.len() == 33).ok_or("crypto_failed")?;
    let who = [half[32] ^ u8::from(by == By::Them)];
    hmac(&half[..32], &[&who, purpose, about].concat())
}

#[cfg(test)]
#[path = "../../tests/unit/quick/known.rs"]
mod tests;
