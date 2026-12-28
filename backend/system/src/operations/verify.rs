//! Reads a finished copy back from the drive and compares it with the original, byte by byte.

use std::{
    fs::{self, File},
    io::Read,
    os::windows::fs::OpenOptionsExt,
    path::Path,
    time::Duration,
};

use windows::Win32::Storage::FileSystem::{FILE_FLAG_NO_BUFFERING, FILE_FLAG_SEQUENTIAL_SCAN};

use super::{OperationError, partial::SHARE_ALL, signals::Gate};

/// Read at a time. Drives want whole blocks, at places in memory that fit them.
const PIECE: usize = 1 << 20;
const BLOCK: usize = 4096;
/// FAT keeps dates only this exactly.
const SAME_DATE: Duration = Duration::from_secs(2);

/// Fails with `VerifyFailed` when the two differ. `moved` hears how many bytes were compared.
pub(super) fn compare(from: &Path, copy: &Path, gate: &Gate, moved: &dyn Fn(i64)) -> Result<(), OperationError> {
    #[cfg(test)]
    tests::spoil(from, copy);
    // Past the memory of Windows, because that one may still hold what the drive never got.
    let open = |path: &Path| {
        let flags = FILE_FLAG_NO_BUFFERING.0 | FILE_FLAG_SEQUENTIAL_SCAN.0;
        File::options().read(true).share_mode(SHARE_ALL).custom_flags(flags).open(path)
    };
    let (mut left, mut right) = (open(from)?, open(copy)?);
    let (mut one, mut other) = (Piece::new(), Piece::new());
    loop {
        if !gate.pass() {
            return Err(OperationError::Cancelled);
        }
        let (one, other) = (one.read(&mut left)?, other.read(&mut right)?);
        if one != other {
            return Err(if is_changed(from, copy) { OperationError::InUse } else { OperationError::VerifyFailed });
        }
        moved(one.len() as i64);
        // Only the end of a file does not fill a piece.
        if one.len() < PIECE {
            return Ok(());
        }
    }
}

/// Whether someone wrote to the original after it was copied. The copy has its old date.
fn is_changed(from: &Path, copy: &Path) -> bool {
    let date = |path| fs::symlink_metadata(path).and_then(|data| data.modified());
    let (Ok(from), Ok(copy)) = (date(from), date(copy)) else { return false };
    from.duration_since(copy).unwrap_or_else(|earlier| earlier.duration()) > SAME_DATE
}

struct Piece {
    room: Vec<u8>,
    /// Where the first whole block begins.
    start: usize,
}

impl Piece {
    fn new() -> Self {
        let room = vec![0; PIECE + BLOCK];
        let start = room.as_ptr().align_offset(BLOCK).min(BLOCK);
        Self { room, start }
    }

    fn read(&mut self, file: &mut File) -> Result<&[u8], OperationError> {
        let piece = &mut self.room[self.start..self.start + PIECE];
        let length = file.read(piece)?;
        Ok(&piece[..length])
    }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/verify.rs"]
pub(super) mod tests;
