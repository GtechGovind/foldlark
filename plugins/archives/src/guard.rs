//! Keeps an archive from filling the drive.

use std::path::{Path, PathBuf};

use backend_system::drives::space;

use crate::error::{Code, TOO_LARGE};

/// Below this size nothing is suspicious.
const FINE: u64 = 100 << 20;
/// Text packs to a tenth or less, and only made-up content to much less than this.
const MOST_TIMES: u64 = 200;
/// Free space is looked at again after this much.
const LOOK_AFTER: u64 = 64 << 20;
/// Windows needs some room, so an archive that lied about its size does not get the last of it.
const KEEP_FREE: u64 = 512 << 20;

pub struct Guard {
    archive: u64,
    folder: PathBuf,
    allow_large: bool,
    /// What the archive says it needs. Zero when it does not say.
    announced: u64,
    written: u64,
    look_at: u64,
}

impl Guard {
    /// For files that go into `folder`, from an archive of `archive` bytes.
    pub fn new(folder: &Path, archive: u64, allow_large: bool) -> Self {
        Self { archive, folder: folder.into(), allow_large, announced: 0, written: 0, look_at: LOOK_AFTER }
    }

    /// What the archive says about itself, before anything is written.
    pub fn announce(&mut self, bytes: u64) -> Result<(), Code> {
        self.announced = bytes;
        self.check_size(bytes)?;
        // A drive that does not tell its space tells when it is full.
        if space(&self.folder).is_ok_and(|space| space.free < bytes) { Err("disk_full") } else { Ok(()) }
    }

    /// What really arrives. Call it before writing.
    pub fn write(&mut self, bytes: u64) -> Result<(), Code> {
        self.written = self.written.saturating_add(bytes);
        if self.written <= self.announced {
            return Ok(());
        }
        self.check_size(self.written)?;
        if self.written >= self.look_at {
            self.look_at = self.written + LOOK_AFTER;
            if space(&self.folder).is_ok_and(|space| space.free < KEEP_FREE) {
                return Err("disk_full");
            }
        }
        Ok(())
    }

    fn check_size(&self, bytes: u64) -> Result<(), Code> {
        let is_too_much = bytes > FINE && bytes / MOST_TIMES > self.archive;
        if is_too_much && !self.allow_large { Err(TOO_LARGE) } else { Ok(()) }
    }

    pub fn written(&self) -> u64 {
        self.written
    }
}

#[cfg(test)]
#[path = "../tests/unit/guard.rs"]
mod tests;
