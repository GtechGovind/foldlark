//! What a device says about itself on the network.
//!
//! Source: google/nearby (Apache 2.0), connections/implementation/wifi_lan_service_info.cc and
//! sharing/advertisement.cc.

use backend_core::operations::received::received_name;
use plugin_api::sharing::Kind;

use crate::{
    crypto::{bytes, random, text},
    files::Code,
};

/// The kind of service: the first bytes of SHA-256 of "NearbySharing".
pub const SERVICE: &str = "_FC9F5ED42C8A._tcp.local";
const HASH: [u8; 3] = [0xFC, 0x9F, 0x5E];
/// Version 1, for one connection between two devices.
const START: u8 = 0x23;
/// Names are cut here, so that they fit into one record.
const LONGEST: usize = 60;

/// This PC, for as long as it can be seen.
pub struct Me {
    pub id: String,
    pub name: String,
    pub description: Vec<u8>,
}

impl Me {
    /// Each time under a new number, so that nobody can follow this PC from place to place.
    pub fn new(name: &str) -> Result<Self, Code> {
        const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
        const LAPTOP: u8 = 3;
        let id = random::<4>()?.map(|byte| char::from(SIGNS[usize::from(byte) % SIGNS.len()])).iter().collect();
        let name = cut(name);
        let description = [&[LAPTOP << 1][..], &random::<16>()?, &[name.len() as u8], name.as_bytes()].concat();
        Ok(Self { id, name: name.into(), description })
    }

    /// The name of the record.
    pub fn record(&self) -> String {
        text(&[&[START], self.id.as_bytes(), &HASH, &[0, 0]].concat())
    }
}

/// The number of a device, from the name of its record.
pub fn id(record: &str) -> Option<String> {
    let bytes = bytes(record)?;
    let (start, rest) = bytes.split_first()?;
    let (id, rest) = rest.split_at_checked(4)?;
    let is_ours = start >> 5 == 1 && rest.starts_with(&HASH) && id.iter().all(u8::is_ascii_alphanumeric);
    is_ours.then(|| String::from_utf8_lossy(id).into_owned())
}

/// Name and kind of a device. A phone that hides its name has none.
pub fn describe(description: &[u8]) -> Option<(Option<String>, Kind)> {
    let (first, rest) = description.split_first()?;
    let kind = match first >> 1 & 7 {
        1 | 5 => Kind::Phone,
        2 => Kind::Tablet,
        3 => Kind::Computer,
        _ => Kind::Other,
    };
    let rest = rest.get(16..)?;
    if first >> 4 & 1 == 1 {
        return Some((None, kind));
    }
    let (size, rest) = rest.split_first()?;
    let name = std::str::from_utf8(rest.get(..usize::from(*size))?).ok()?;
    Some((Some(clean(name)).filter(|name| !name.is_empty()), kind))
}

/// One line to show, without signs that could change what the user reads.
pub fn clean(name: &str) -> String {
    let name = name.replace(['/', '\\', '"', ':', '|', '?', '*', '<', '>'], " ");
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() { name } else { cut(&received_name(&name)).into() }
}

fn cut(name: &str) -> &str {
    &name[..name.floor_char_boundary(LONGEST)]
}

#[cfg(test)]
#[path = "../../tests/unit/quick/name.rs"]
mod tests;
