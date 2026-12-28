//! When a photo was taken, as the camera wrote it at the start of the file.

use crate::items::{Taken, taken_at};

/// The part of the file that cameras write first, and that has the date.
const EXIF: u32 = 0x8769;
/// When the picture was taken, and when it became a file. The first is better.
const DATES: [u32; 2] = [0x9003, 0x9004];

/// Reads the first bytes of a JPEG, or of a raw photo that is built like a TIFF. `None` when it says no date there.
pub fn taken_in_photo(start: &[u8]) -> Option<Taken> {
    let tiff = if start.starts_with(&[0xff, 0xd8]) { exif_of_jpeg(start)? } else { start };
    let tiff = Tiff {
        is_little: tiff
            .starts_with(b"II*\0")
            .then_some(true)
            .or_else(|| tiff.starts_with(b"MM\0*").then_some(false))?,
        bytes: tiff,
    };
    let exif = tiff.find(tiff.long(4)?, EXIF)?;
    let exif = tiff.long(exif + 8)?;
    DATES.into_iter().find_map(|date| {
        let entry = tiff.find(exif, date)?;
        let at = tiff.long(entry + 8)? as usize;
        read_date(tiff.bytes.get(at..at.checked_add(19)?)?)
    })
}

/// Whether a file starts like a picture or a video that may keep a date, so that it is worth to ask further.
pub fn is_media(start: &[u8]) -> bool {
    const STARTS: [&[u8]; 11] = [
        b"\xff\xd8",
        // Raw photos and TIFF.
        b"II",
        b"MM",
        b"FUJIFILM",
        b"\0MRM",
        b"FOVb",
        b"\x89PNG",
        // WebP and AVI.
        b"RIFF",
        // Matroska, Windows Media and MPEG.
        b"\x1a\x45\xdf\xa3",
        b"\x30\x26\xb2\x75",
        b"\0\0\x01",
    ];
    // MP4, QuickTime, HEIC, AVIF and CR3 are made of parts with a name behind the length.
    const PARTS: [&[u8]; 7] = [b"ftyp", b"moov", b"mdat", b"wide", b"free", b"skip", b"pnot"];
    // The packets of a camcorder begin with this, sometimes behind a time.
    let is_stream = |at: usize| start.get(at) == Some(&0x47) && start.get(at + 188 + at) == Some(&0x47);
    STARTS.iter().any(|known| start.starts_with(known))
        || start.get(4..8).is_some_and(|name| PARTS.contains(&name))
        || is_stream(0)
        || is_stream(4)
}

/// Goes from part to part until the one with the camera's notes.
fn exif_of_jpeg(jpeg: &[u8]) -> Option<&[u8]> {
    let mut at = 2;
    loop {
        let [0xff, kind, high, low] = *jpeg.get(at..at + 4)? else { return None };
        let length = usize::from(u16::from_be_bytes([high, low]));
        let end = (at + 2 + length).min(jpeg.len());
        let part = jpeg.get(at + 4..end)?;
        match part.strip_prefix(b"Exif\0\0") {
            Some(exif) if kind == 0xe1 => return Some(exif),
            // The picture itself begins, so no more notes come.
            _ if kind == 0xda || length < 2 => return None,
            _ => at += 2 + length,
        }
    }
}

struct Tiff<'a> {
    bytes: &'a [u8],
    is_little: bool,
}

impl Tiff<'_> {
    fn short(&self, at: u32) -> Option<u32> {
        let two = self.bytes.get(at as usize..)?.first_chunk()?;
        Some(u32::from(if self.is_little { u16::from_le_bytes(*two) } else { u16::from_be_bytes(*two) }))
    }

    fn long(&self, at: u32) -> Option<u32> {
        let four = self.bytes.get(at as usize..)?.first_chunk()?;
        Some(if self.is_little { u32::from_le_bytes(*four) } else { u32::from_be_bytes(*four) })
    }

    /// Where the entry `wanted` is in the list at `list`.
    fn find(&self, list: u32, wanted: u32) -> Option<u32> {
        let first = list.checked_add(2)?;
        (0..self.short(list)?)
            .map_while(|entry| first.checked_add(entry * 12))
            .find(|entry| self.short(*entry) == Some(wanted))
            // Everything is read behind it, so there has to be room to count.
            .filter(|entry| *entry < u32::MAX - 12)
    }
}

/// Such as `2024:01:02 10:11:12`.
fn read_date(text: &[u8]) -> Option<Taken> {
    let text = str::from_utf8(text).ok()?;
    let mut numbers = text.split([':', ' ']).map(|part| part.parse().ok());
    let mut next = || numbers.next().flatten();
    taken_at(next()?, next()?, next()?, next()?, next()?, next()?)
}

#[cfg(test)]
#[path = "../../tests/unit/preview/taken.rs"]
mod tests;
