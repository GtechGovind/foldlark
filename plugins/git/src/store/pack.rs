//! Many objects in one file, with a sorted list of where each one is.

use std::{
    fs::{self, File},
    os::windows::fs::FileExt,
    path::Path,
};

use backend_system::security::hash::Kind;
use miniz_oxide::inflate::{
    TINFLStatus,
    core::{DecompressorOxide, decompress, inflate_flags},
};

use super::{DAMAGED, Problem, UNKNOWN, objects::LARGEST};

const MAGIC: [u8; 8] = [0xFF, b't', b'O', b'c', 0, 0, 0, 2];
/// The list begins with how many names start with each byte or a lower one.
const NAMES: usize = MAGIC.len() + 256 * 4;
/// Read in steps of this size, because only the unpacked size is known.
const STEP: usize = 64 * 1024;
const KINDS: [&[u8]; 4] = [b"commit", b"tree", b"blob", b"tag"];

pub struct Pack {
    list: Vec<u8>,
    data: File,
    count: usize,
    id_size: usize,
}

pub enum Found {
    Whole(&'static [u8], Vec<u8>),
    /// Changes to the object at this position of the same file.
    ChangeOfPosition(u64, Vec<u8>),
    /// Changes to the object with this name.
    ChangeOf(Vec<u8>, Vec<u8>),
}

impl Pack {
    pub fn open(list: &Path, hash: Kind) -> Result<Self, Problem> {
        let data = File::open(list.with_extension("pack")).map_err(|_| DAMAGED)?;
        let list = fs::read(list).map_err(|_| DAMAGED)?;
        if !list.starts_with(&MAGIC) {
            return Err(UNKNOWN);
        }
        let count = number(&list, NAMES - 4).ok_or(DAMAGED)? as usize;
        let id_size = hash.size();
        // Names, checksums and positions.
        if list.len() < NAMES + count * (id_size + 8) {
            return Err(DAMAGED);
        }
        Ok(Self { list, data, count, id_size })
    }

    /// Where the object is in the file.
    pub fn position(&self, id: &[u8]) -> Option<u64> {
        let first = usize::from(*id.first()?);
        let below = |byte: usize| number(&self.list, MAGIC.len() + byte * 4).map(|count| count as usize);
        let mut from = if first == 0 { 0 } else { below(first - 1)? };
        let mut to = below(first)?.min(self.count);
        while from < to {
            let middle = from + (to - from) / 2;
            let start = NAMES + middle * self.id_size;
            match self.list.get(start..start + self.id_size)?.cmp(id) {
                std::cmp::Ordering::Less => from = middle + 1,
                std::cmp::Ordering::Greater => to = middle,
                std::cmp::Ordering::Equal => return self.place(middle),
            }
        }
        None
    }

    fn place(&self, at: usize) -> Option<u64> {
        let places = NAMES + self.count * (self.id_size + 4);
        let short = number(&self.list, places + at * 4)?;
        if short >> 31 == 0 {
            return Some(short.into());
        }
        // Beyond two gigabytes the real position is in another list.
        let long = places + self.count * 4 + (short & 0x7FFF_FFFF) as usize * 8;
        Some(u64::from(number(&self.list, long)?) << 32 | u64::from(number(&self.list, long + 4)?))
    }

    pub fn read(&self, at: u64) -> Result<Found, Problem> {
        let mut start = [0; 64];
        let have = self.data.seek_read(&mut start, at).map_err(|_| DAMAGED)?;
        let mut head = start[..have].iter().copied();
        let mut next = || head.next().ok_or(DAMAGED);
        let mut byte = next()?;
        let (kind, mut size, mut shift, mut used) = (byte >> 4 & 7, u64::from(byte & 15), 4, 1);
        while byte & 0x80 != 0 {
            byte = next()?;
            size |= u64::from(byte & 0x7F).checked_shl(shift).ok_or(DAMAGED)?;
            (shift, used) = (shift + 7, used + 1);
        }
        let size = usize::try_from(size).ok().filter(|size| *size <= LARGEST).ok_or(DAMAGED)?;
        match kind {
            1..=4 => Ok(Found::Whole(KINDS[usize::from(kind) - 1], self.unpack(at + used, size)?)),
            6 => {
                byte = next()?;
                let mut back = u64::from(byte & 0x7F);
                used += 1;
                while byte & 0x80 != 0 {
                    byte = next()?;
                    back = (back + 1).checked_mul(128).ok_or(DAMAGED)? | u64::from(byte & 0x7F);
                    used += 1;
                }
                let from = at.checked_sub(back).filter(|from| *from < at).ok_or(DAMAGED)?;
                Ok(Found::ChangeOfPosition(from, self.unpack(at + used, size)?))
            }
            7 => {
                let place = used as usize..used as usize + self.id_size;
                let from = start[..have].get(place).ok_or(DAMAGED)?.to_vec();
                Ok(Found::ChangeOf(from, self.unpack(at + used + self.id_size as u64, size)?))
            }
            _ => Err(DAMAGED),
        }
    }

    fn unpack(&self, mut at: u64, size: usize) -> Result<Vec<u8>, Problem> {
        let mut state = Box::<DecompressorOxide>::default();
        // One more, so that the end is noticed even when nothing is left to write.
        let mut out = vec![0; size + 1];
        let (mut written, mut waiting) = (0, Vec::new());
        loop {
            let kept = waiting.len();
            waiting.resize(kept + STEP.min(size + 128), 0);
            let read = self.data.seek_read(&mut waiting[kept..], at).map_err(|_| DAMAGED)?;
            waiting.truncate(kept + read);
            at += read as u64;
            let more = if read == 0 { 0 } else { inflate_flags::TINFL_FLAG_HAS_MORE_INPUT };
            let flags = inflate_flags::TINFL_FLAG_PARSE_ZLIB_HEADER
                | inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF
                | more;
            let (status, used, made) = decompress(&mut state, &waiting, &mut out, written, flags);
            waiting.drain(..used);
            written += made;
            match status {
                TINFLStatus::Done if written == size => {
                    out.truncate(size);
                    return Ok(out);
                }
                TINFLStatus::NeedsMoreInput if read > 0 => {}
                _ => return Err(DAMAGED),
            }
        }
    }
}

/// Makes an object from an older one and a list of changes.
pub fn apply(from: &[u8], change: &[u8]) -> Result<Vec<u8>, Problem> {
    let mut rest = change;
    if length(&mut rest)? != from.len() {
        return Err(DAMAGED);
    }
    let size = length(&mut rest)?;
    if size > LARGEST {
        return Err(DAMAGED);
    }
    let mut made = Vec::with_capacity(size);
    while let Some((&order, after)) = rest.split_first() {
        rest = after;
        if order & 0x80 == 0 {
            // The next bytes are new. Zero has no meaning yet.
            let (new, after) = rest.split_at_checked(order.into()).filter(|_| order > 0).ok_or(DAMAGED)?;
            made.extend_from_slice(new);
            rest = after;
        } else {
            let mut value = |bits: std::ops::Range<u32>| -> Result<usize, Problem> {
                let mut value = 0;
                for (at, bit) in bits.enumerate() {
                    if order >> bit & 1 == 1 {
                        let (&byte, after) = rest.split_first().ok_or(DAMAGED)?;
                        value |= usize::from(byte) << (8 * at);
                        rest = after;
                    }
                }
                Ok(value)
            };
            let start = value(0..4)?;
            let count = match value(4..7)? {
                0 => 0x10000,
                count => count,
            };
            made.extend_from_slice(from.get(start..start + count).ok_or(DAMAGED)?);
        }
        if made.len() > size {
            return Err(DAMAGED);
        }
    }
    if made.len() == size { Ok(made) } else { Err(DAMAGED) }
}

/// A number with seven bits in each byte, the lowest first.
fn length(rest: &mut &[u8]) -> Result<usize, Problem> {
    let (mut value, mut shift) = (0_usize, 0);
    loop {
        let (&byte, after) = rest.split_first().ok_or(DAMAGED)?;
        *rest = after;
        value |= usize::from(byte & 0x7F).checked_shl(shift).ok_or(DAMAGED)?;
        shift += 7;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_be_bytes)
}

#[cfg(test)]
#[path = "../../tests/unit/store/pack.rs"]
mod tests;
