//! Folders where work is prepared, next to the place it goes to. Only complete things leave them.
//!
//! Each one is noted in the app's own folder, so one that a crash left behind is removed later.

use std::{
    ffi::OsString,
    fs,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicU32, Ordering},
};

use backend_system::{
    folders::{hide, long_path},
    operations::OperationError,
};

use super::Archives;

const NAME: &str = "~undofold-";

/// Removed with everything in it when dropped.
pub struct Staging {
    pub folder: PathBuf,
    note: PathBuf,
}

impl Archives {
    /// A new empty folder in `beside`. The user sees it only when hidden files are shown.
    pub fn staging(&self, beside: &Path) -> Result<Staging, &'static str> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let code = |error: std::io::Error| OperationError::from(error).code();
        let notes = self.notes();
        fs::create_dir_all(&notes).map_err(code)?;
        let name = format!("{NAME}{}-{}", process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = beside.join(&name);
        let note = notes.join(name);
        let bytes: Vec<u8> = folder.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect();
        fs::write(&note, bytes).map_err(code)?;
        let staging = Staging { folder, note };
        fs::create_dir(exact(&staging.folder)).map_err(code)?;
        // Only the look of it, so not worth a message.
        let _ = hide(&staging.folder);
        Ok(staging)
    }

    /// Removes what a crash left behind. Call it before any new work.
    pub fn remove_unfinished(&self) {
        for note in fs::read_dir(self.notes()).into_iter().flatten().flatten() {
            let bytes = fs::read(note.path()).unwrap_or_default();
            let units: Vec<u16> = bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
            let folder = PathBuf::from(OsString::from_wide(&units));
            // Only folders of ours, whatever the note says.
            let is_ours = folder.is_absolute()
                && folder.file_name() == Some(&note.file_name())
                && note.file_name().to_string_lossy().starts_with(NAME);
            if is_ours {
                drop(Staging { folder, note: note.path() });
            }
        }
    }

    fn notes(&self) -> PathBuf {
        self.0.data.join("unfinished")
    }
}

impl Staging {
    /// Removes what is in it, to begin again.
    pub fn clear(&self) -> Result<(), &'static str> {
        let folder = exact(&self.folder);
        let again = || {
            fs::remove_dir_all(&folder)?;
            fs::create_dir(&folder)
        };
        again().map_err(|error| OperationError::from(error).code())?;
        let _ = hide(&self.folder);
        Ok(())
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let folder = exact(&self.folder);
        let removed = fs::remove_dir_all(&folder);
        // While its drive is away, or a file is busy, the note stays for the next start.
        if removed.is_ok() || matches!(fs::exists(&folder), Ok(false)) && folder.parent().is_some_and(Path::exists) {
            let _ = fs::remove_file(&self.note);
        }
    }
}

fn exact(folder: &Path) -> PathBuf {
    long_path(folder).unwrap_or_else(|_| folder.into())
}

#[cfg(test)]
#[path = "../../tests/unit/archives/staging.rs"]
mod tests;
