//! Which copies of the app work with one data folder.
//!
//! Mostly there is one. But when that one does not answer, a later one opens its own window, and then two use the
//! same history and the same folders. What the other one does right now must not pass for what a crash left.

use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind},
    os::windows::fs::OpenOptionsExt,
    path::Path,
    process,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
};

/// Each copy holds a file of its own open in this folder.
const FOLDER: &str = "running";
/// Held while a copy joins or cleans up, so that these never happen at the same time.
const GATE: &str = "gate";
/// `FILE_FLAG_DELETE_ON_CLOSE`: Windows deletes the file with the process, also after a crash.
const DELETE_ON_CLOSE: u32 = 0x0400_0000;
/// Without the right to delete, so that no other copy can remove the file.
const FILE_SHARE_READ: u32 = 1;

/// This copy among the others.
#[derive(Default)]
pub struct Present(Mutex<Option<Own>>);

struct Own {
    name: OsString,
    /// Others see that this copy is there as long as this is open.
    _file: File,
}

impl Present {
    /// Shows other copies that this one uses `data`, for as long as it lives. Then does `work`, unless another copy
    /// is there. One that comes meanwhile waits until the work is done.
    pub fn when_alone<T>(&self, data: &Path, work: impl FnOnce() -> T) -> Option<T> {
        let mut own = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // Without an answer another copy may be there.
        let (_gate, is_alone) = join(&data.join(FOLDER), &mut own).ok()?;
        is_alone.then(work)
    }

    /// For the end of this copy, so that its folder can be deleted.
    pub fn leave(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// The way in, which is closed for others until the file is dropped, and whether nobody else is there.
fn join(folder: &Path, own: &mut Option<Own>) -> io::Result<(File, bool)> {
    fs::create_dir_all(folder)?;
    let gate = OpenOptions::new().write(true).create(true).truncate(false).open(folder.join(GATE))?;
    gate.lock()?;
    let mut is_alone = true;
    for file in fs::read_dir(folder)? {
        let file = file?;
        let is_ours = own.as_ref().is_some_and(|own| own.name == file.file_name());
        // One that a power cut left can be removed. One that a copy holds cannot.
        if file.file_name() != GATE && !is_ours && is_held(&file.path()) {
            is_alone = false;
        }
    }
    if own.is_none() {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = OsString::from(format!("{}-{}", process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let mut options = OpenOptions::new();
        let file = options.write(true).create_new(true).share_mode(FILE_SHARE_READ).custom_flags(DELETE_ON_CLOSE);
        *own = Some(Own { _file: file.open(folder.join(&name))?, name });
    }
    Ok((gate, is_alone))
}

fn is_held(file: &Path) -> bool {
    fs::remove_file(file).is_err_and(|error| error.kind() != ErrorKind::NotFound)
}

#[cfg(test)]
#[path = "../tests/unit/present.rs"]
mod tests;
