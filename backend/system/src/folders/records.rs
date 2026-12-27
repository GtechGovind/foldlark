//! Reads the packed records Windows returns for folder contents and folder changes.
//!
//! Every read is checked against the buffer's end, because a network drive may answer anything.

use std::{ffi::OsString, os::windows::ffi::OsStringExt};

/// Memory for Windows to fill, at an address it accepts.
pub struct Buffer(Vec<u64>);

impl Buffer {
    pub fn new(bytes: usize) -> Self {
        Self(vec![0; bytes / size_of::<u64>()])
    }

    pub fn pointer(&mut self) -> *mut core::ffi::c_void {
        self.0.as_mut_ptr().cast()
    }

    pub fn size(&self) -> u32 {
        u32::try_from(self.0.len() * size_of::<u64>()).unwrap_or(u32::MAX)
    }

    /// The contents as 16-bit units, the size of one letter in a name.
    pub fn units(&self) -> &[u16] {
        // SAFETY: the whole vector is initialised, and every u64 is four valid u16.
        unsafe { std::slice::from_raw_parts(self.0.as_ptr().cast(), self.0.len() * 4) }
    }
}

/// Each record, from its start to the buffer's end. A record begins with the distance to the next one.
pub fn records(units: &[u16]) -> impl Iterator<Item = &[u16]> {
    let mut rest = Some(units);
    std::iter::from_fn(move || {
        let record = rest.take()?;
        let next = u32_at(record, 0) as usize / 2;
        rest = if next == 0 { None } else { record.get(next..) };
        Some(record)
    })
}

/// The number at `byte`, or zero past the end.
pub fn u32_at(record: &[u16], byte: usize) -> u32 {
    let part = |index| record.get(byte / 2 + index).copied().map_or(0, u32::from);
    part(0) | part(1) << 16
}

/// The number at `byte`, or zero past the end.
pub fn u64_at(record: &[u16], byte: usize) -> u64 {
    u64::from(u32_at(record, byte)) | u64::from(u32_at(record, byte + 4)) << 32
}

/// The name of `bytes` length at `byte`, cut at the buffer's end.
pub fn name_at(record: &[u16], byte: usize, bytes: u32) -> OsString {
    let name = record.get(byte / 2..).unwrap_or_default();
    OsString::from_wide(&name[..name.len().min(bytes as usize / 2)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_are_split_and_broken_ones_do_not_crash() {
        let units = [4, 0, 8, 0, 0, 0, 65, 66];
        let all: Vec<_> = records(&units[..]).collect();
        assert_eq!(all.len(), 3, "the third record points far past the end");
        assert_eq!(name_at(all[2], 0, 400), "AB");
        assert_eq!(u64_at(all[2], 0), 65 | 66 << 16);
        assert_eq!(name_at(all[2], 90, 2), "");
    }
}
