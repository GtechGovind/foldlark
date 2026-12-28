//! Writes what arrives to the disk, whole or not at all.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
    time::{Duration, Instant},
};

/// How often the app hears how far it is.
const TELL_AFTER: Duration = Duration::from_millis(100);

/// Saves `pieces` at `to`. When anything goes wrong, or it is not exactly `bytes`, no file is left.
pub fn save(
    pieces: impl Iterator<Item = Result<Vec<u8>, &'static str>>,
    bytes: u64,
    to: &Path,
    tell: &mut dyn FnMut(u64),
) -> Result<(), &'static str> {
    let mut file = File::create(to).map_err(|error| code(&error))?;
    let saved = write(pieces, bytes, &mut file, tell).and_then(|()| file.sync_all().map_err(|error| code(&error)));
    drop(file);
    if saved.is_err() {
        // The app also removes what it did not ask for, so an error here changes nothing.
        let _ = fs::remove_file(to);
    }
    saved
}

fn write(
    pieces: impl Iterator<Item = Result<Vec<u8>, &'static str>>,
    bytes: u64,
    to: &mut impl Write,
    tell: &mut dyn FnMut(u64),
) -> Result<(), &'static str> {
    let (mut done, mut told) = (0, Instant::now());
    for piece in pieces {
        let piece = piece?;
        done += piece.len() as u64;
        if done > bytes {
            return Err("too_big");
        }
        to.write_all(&piece).map_err(|error| code(&error))?;
        if told.elapsed() >= TELL_AFTER {
            tell(done);
            told = Instant::now();
        }
    }
    if done == bytes { Ok(()) } else { Err("cut_off") }
}

fn code(error: &io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => "disk_full",
        io::ErrorKind::PermissionDenied => "access_denied",
        _ => "not_saved",
    }
}

#[cfg(test)]
#[path = "../tests/unit/save.rs"]
mod tests;
