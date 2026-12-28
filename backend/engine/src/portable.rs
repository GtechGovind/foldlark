//! Running from a folder: everything the app keeps lies beside the program, and nothing in Windows changes.
//!
//! A folder named `Foldlark data` beside the program turns this on. When nothing can be written there, such as
//! on a locked USB stick, the app works on a copy in the temporary folder, which is gone after it ends.

use std::{
    fs::{self, File, OpenOptions},
    io,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

/// The folder that turns it on.
const FOLDER: &str = "Foldlark data";
/// What the copy needs to look the same. The rest is made again when it is needed.
const COPIED: [&str; 6] =
    ["settings.json", "app.db", "app.db-wal", "session.json", "session.opening", "workspaces.json"];
/// Copies begin with this name, with the process id behind it.
const COPY: &str = "Foldlark copy ";
/// Held open in a copy while its app runs.
const IN_USE: &str = "in-use";

/// Where a program that runs from a folder keeps its things.
pub fn folder_beside(program: &Path) -> Option<PathBuf> {
    program.parent().map(|parent| parent.join(FOLDER)).filter(|folder| folder.is_dir())
}

/// A copy of the data for a folder that cannot be written to. Dropping it removes the copy.
pub struct ReadOnlyCopy {
    pub data: PathBuf,
    in_use: Option<File>,
}

impl ReadOnlyCopy {
    /// `None` when `data` can be written to, so that no copy is needed.
    pub fn when_needed(data: &Path, temp: &Path) -> io::Result<Option<Self>> {
        if can_write(data) {
            return Ok(None);
        }
        remove_old(temp);
        let folder = temp.join(format!("{COPY}{}", std::process::id()));
        fs::create_dir_all(&folder)?;
        // Without sharing, so that nobody else can remove it.
        let in_use =
            OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(folder.join(IN_USE))?;
        let copy = Self { data: folder, in_use: Some(in_use) };
        for name in COPIED {
            match fs::read(data.join(name)) {
                // Not copied as a file, because that would copy "read-only" as well.
                Ok(content) => fs::write(copy.data.join(name), content)?,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Ok(Some(copy))
    }
}

impl Drop for ReadOnlyCopy {
    fn drop(&mut self) {
        self.in_use = None;
        // What is still open stays until the next start from such a folder.
        let _ = fs::remove_dir_all(&self.data);
    }
}

fn can_write(folder: &Path) -> bool {
    let test = folder.join("write.test");
    let written = fs::write(&test, b"").is_ok();
    let _ = fs::remove_file(&test);
    written
}

/// Removes copies whose app ended without doing so.
fn remove_old(temp: &Path) {
    let Ok(entries) = fs::read_dir(temp) else { return };
    for folder in entries.flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with(COPY)) {
        let folder = folder.path();
        // This fails while its app runs, and in a folder that is not one of ours.
        if fs::remove_file(folder.join(IN_USE)).is_ok() {
            let _ = fs::remove_dir_all(&folder);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/portable.rs"]
mod tests;
