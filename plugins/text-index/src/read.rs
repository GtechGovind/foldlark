//! Reads the text of a file in any encoding, a block at a time.

use std::path::Path;

use backend_core::preview::{Encoding, detect};
use backend_system::{
    folders::long_path,
    media::{MediaError, PreviewFile},
};

/// Enough to tell text from other data, and the whole of most files.
const HEAD: usize = 64 * 1024;
const BLOCK: usize = 1024 * 1024;
/// A line longer than this is cut.
const LONGEST: usize = 4 * BLOCK;
/// Larger files are not read. Reading one would take longer than all others together.
const LARGEST: u64 = 100 << 20;

/// Why a file was passed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skipped {
    /// Pictures, programs and other data without text.
    NotText,
    TooLarge,
    /// Gone, closed to us, in use or only in the cloud. It may be readable later.
    Closed,
}

impl From<MediaError> for Skipped {
    fn from(_: MediaError) -> Self {
        Self::Closed
    }
}

/// Gives whole lines in UTF-8 to `lines` until it returns true. The memory is used again for the next file.
pub fn read_text(path: &Path, buffers: &mut Buffers, lines: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), Skipped> {
    let file = PreviewFile::open(&long_path(path).map_err(|_| Skipped::Closed)?)?;
    let size = file.size();
    if size > LARGEST {
        return Err(Skipped::TooLarge);
    }
    let Buffers { bytes, text } = buffers;
    text.clear();
    let (mut position, mut encoding) = (0, Encoding::Utf8);
    loop {
        let wanted = if position == 0 { HEAD } else { BLOCK };
        bytes.resize(wanted.min((size - position) as usize), 0);
        let got = file.read_at(position, bytes).map_err(|_| Skipped::Closed)?;
        // A file that became shorter ends here.
        let is_last = got < wanted;
        let mut new = &bytes[..got];
        if position == 0 {
            let (found, mark) = detect(new, is_last).ok_or(Skipped::NotText)?;
            encoding = found;
            new = &new[mark..];
        }
        position += got as u64;
        match encoding {
            Encoding::Utf8 => text.extend_from_slice(new),
            _ => text.extend_from_slice(encoding.decode(new).as_bytes()),
        }
        let end = match memchr::memrchr(b'\n', text) {
            _ if is_last => text.len(),
            Some(newline) => newline + 1,
            None if text.len() > LONGEST => text.len(),
            None => 0,
        };
        if (end > 0 && lines(&text[..end])) || is_last {
            return Ok(());
        }
        text.drain(..end);
    }
}

#[derive(Default)]
pub struct Buffers {
    bytes: Vec<u8>,
    text: Vec<u8>,
}

#[cfg(test)]
#[path = "../tests/unit/read.rs"]
mod tests;
