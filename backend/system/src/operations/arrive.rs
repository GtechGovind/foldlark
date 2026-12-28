//! A file that comes from somewhere without a path, such as a phone. It gets its name only when it is complete.

use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};

use windows::{
    Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW},
    core::HSTRING,
};

use super::OperationError;
use crate::folders::long_path;

/// Nobody else gives files such names, so one that is left after a crash can be removed.
const START: &str = "~undofold-";
const END: &str = ".part";

/// Dropping it before the end removes what is there so far.
pub struct Arriving {
    /// `None` once it is closed.
    file: Option<File>,
    part: PathBuf,
}

impl Arriving {
    /// Begins a file in `folder`, which must be there.
    pub fn new(folder: &Path) -> Result<Self, OperationError> {
        let folder = long_path(folder).map_err(|_| OperationError::BadName)?;
        let part = folder.join(format!("{START}{}{END}", std::process::id()));
        // What a crash left under this name is of no use to anyone.
        Ok(Self { file: Some(File::create(&part)?), part })
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<(), OperationError> {
        match &mut self.file {
            Some(file) => Ok(file.write_all(bytes)?),
            None => Err(OperationError::Failed),
        }
    }

    /// Gives the file its name. Never replaces: a taken name is [`OperationError::AlreadyExists`], and then
    /// another name can be tried.
    pub fn finish(&mut self, to: &Path, modified: Option<SystemTime>) -> Result<(), OperationError> {
        if let Some(file) = self.file.take() {
            if let Some(modified) = modified {
                // A drive may not take the date. The photo itself matters more.
                let _ = file.set_modified(modified);
            }
            // Only then may the camera's own copy be deleted by the user.
            file.sync_all()?;
        }
        let to = long_path(to).map_err(|_| OperationError::BadName)?;
        let (from, to) = (HSTRING::from(self.part.as_path()), HSTRING::from(to.as_path()));
        // SAFETY: both texts live through the call. Without a flag for it, Windows never replaces.
        unsafe { MoveFileExW(&from, &to, MOVEFILE_WRITE_THROUGH) }?;
        self.part = PathBuf::new();
        Ok(())
    }

    /// Whether `name` is of a file that a crash cut off.
    pub fn is_part(name: &str) -> bool {
        let number = name.strip_prefix(START).and_then(|name| name.strip_suffix(END));
        number.is_some_and(|number| number.parse::<u32>().is_ok())
    }
}

impl Drop for Arriving {
    fn drop(&mut self) {
        self.file = None;
        if !self.part.as_os_str().is_empty() {
            // When the drive is gone, nothing can be removed. The next import finds it by its name.
            let _ = fs::remove_file(&self.part);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/arrive.rs"]
mod tests;
