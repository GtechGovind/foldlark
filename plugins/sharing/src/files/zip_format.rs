//! The bytes around the files in a zip file, after its public description (APPNOTE 6.3.10).

use std::path::PathBuf;

use windows::Win32::{
    Foundation::FILETIME, Storage::FileSystem::FileTimeToLocalFileTime,
    System::WindowsProgramming::FileTimeToDosDateTime,
};

/// From here on a number needs the longer fields of the format.
const LARGE: u64 = 0xFFFF_FFFF;
/// The names are UTF-8, and the check number comes after the content.
const FLAGS: u16 = 1 << 11 | 1 << 3;

/// A file or folder in the zip file.
#[derive(Debug)]
pub struct Entry {
    pub path: PathBuf,
    /// Below the shared folder, with `/`. A folder ends with one.
    pub name: String,
    pub size: u64,
    /// As MS-DOS wrote time and date.
    pub changed: [u8; 4],
}

impl Entry {
    pub fn is_folder(&self) -> bool {
        self.name.ends_with('/')
    }

    /// What comes before the content.
    pub fn head(&self) -> Vec<u8> {
        let large = self.size >= LARGE;
        let size = if large { LARGE as u32 } else { 0 };
        let mut to = b"PK\x03\x04".to_vec();
        put16(&mut to, if large { 45 } else { 20 });
        put16(&mut to, FLAGS);
        put16(&mut to, 0);
        to.extend(self.changed);
        [0, size, size].into_iter().for_each(|number| put32(&mut to, number));
        put16(&mut to, self.name.len() as u16);
        put16(&mut to, if large { 20 } else { 0 });
        to.extend(self.name.as_bytes());
        if large {
            put16(&mut to, 1);
            put16(&mut to, 16);
            to.extend([0; 16]);
        }
        to
    }

    /// What comes after the content.
    pub fn tail(&self, crc: u32) -> Vec<u8> {
        let mut to = b"PK\x07\x08".to_vec();
        put32(&mut to, crc);
        for _ in 0..2 {
            if self.size >= LARGE {
                to.extend(self.size.to_le_bytes());
            } else {
                put32(&mut to, self.size as u32);
            }
        }
        to
    }

    /// The line in the list at the end of the file.
    pub fn listed(&self, crc: u32, start: u64) -> Vec<u8> {
        let mut large = Vec::new();
        if self.size >= LARGE {
            large.extend(self.size.to_le_bytes());
            large.extend(self.size.to_le_bytes());
        }
        if start >= LARGE {
            large.extend(start.to_le_bytes());
        }
        let version = if large.is_empty() { 20 } else { 45 };
        let mut to = b"PK\x01\x02".to_vec();
        put16(&mut to, version);
        put16(&mut to, version);
        put16(&mut to, FLAGS);
        put16(&mut to, 0);
        to.extend(self.changed);
        put32(&mut to, crc);
        put32(&mut to, short(self.size));
        put32(&mut to, short(self.size));
        put16(&mut to, self.name.len() as u16);
        put16(&mut to, if large.is_empty() { 0 } else { large.len() as u16 + 4 });
        to.extend([0; 6]);
        put32(&mut to, if self.is_folder() { 0x10 } else { 0x20 });
        put32(&mut to, short(start));
        to.extend(self.name.as_bytes());
        if !large.is_empty() {
            put16(&mut to, 1);
            put16(&mut to, large.len() as u16);
            to.extend(large);
        }
        to
    }
}

/// The end of the zip file: where the list is and how long.
pub fn end(count: usize, start: u64, size: u64) -> Vec<u8> {
    let mut to = Vec::new();
    if count >= 0xFFFF || start >= LARGE || size >= LARGE {
        to.extend(b"PK\x06\x06");
        to.extend(44_u64.to_le_bytes());
        put16(&mut to, 45);
        put16(&mut to, 45);
        to.extend([0; 8]);
        [count as u64, count as u64, size, start].into_iter().for_each(|number| to.extend(number.to_le_bytes()));
        to.extend(b"PK\x06\x07");
        put32(&mut to, 0);
        to.extend((start + size).to_le_bytes());
        put32(&mut to, 1);
    }
    let count = u16::try_from(count).unwrap_or(u16::MAX);
    to.extend(b"PK\x05\x06");
    put32(&mut to, 0);
    put16(&mut to, count);
    put16(&mut to, count);
    put32(&mut to, short(size));
    put32(&mut to, short(start));
    put16(&mut to, 0);
    to
}

fn short(number: u64) -> u32 {
    number.min(LARGE) as u32
}

fn put16(to: &mut Vec<u8>, number: u16) {
    to.extend(number.to_le_bytes());
}

fn put32(to: &mut Vec<u8>, number: u32) {
    to.extend(number.to_le_bytes());
}

/// Time and date as zip files have them, or 1980 for what lies outside of their years.
pub fn dos_time(windows: u64) -> [u8; 4] {
    let utc = FILETIME { dwLowDateTime: windows as u32, dwHighDateTime: (windows >> 32) as u32 };
    let (mut local, mut date, mut time) = (FILETIME::default(), 0, 0);
    // SAFETY: all of them live during the calls.
    let known = unsafe {
        FileTimeToLocalFileTime(&utc, &mut local).and_then(|()| FileTimeToDosDateTime(&local, &mut date, &mut time))
    };
    if known.is_err() {
        (date, time) = (0x21, 0);
    }
    let ([a, b], [c, d]) = (time.to_le_bytes(), date.to_le_bytes());
    [a, b, c, d]
}

#[cfg(test)]
#[path = "../../tests/unit/files/zip_format.rs"]
mod tests;
