//! Unlocks and locks drives that BitLocker protects.

use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use backend_core::logs::{Job, events};
pub use backend_system::drives::Protection;
use backend_system::{
    drives::{lock, unlock},
    shell::ShellError,
};

use crate::{Engine, Running, drives::Drives};

/// How often we look whether the copy that uses the drive has ended.
const CHECK: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locking {
    /// Files are still being copied to it or from it. It is locked when they are done.
    WaitsForWork,
    Done,
    /// The user closed the window of Windows, and nothing changed.
    Cancelled,
    /// For locking, `failed` mostly means that a program still uses the drive.
    Failed(&'static str),
}

impl Drives {
    /// Windows asks for the password in its own window. It goes straight to Windows: this app never sees it.
    pub fn unlock(&self, root: PathBuf) -> io::Result<Running<Locking>> {
        Running::start("unlock", move |events, _| {
            let job = Job::start(events::DRIVE_UNLOCK);
            events.send(ended(job, unlock_now(&root)));
        })
    }
}

impl Engine {
    /// Dropping the job stops the wait for a running copy.
    pub fn lock_drive(&self, root: PathBuf) -> io::Result<Running<Locking>> {
        let (operations, search) = (self.operations.clone(), self.search.clone());
        Running::start("lock", move |events, cancel| {
            let Ok(stop) = cancel.signal() else { return };
            if operations.uses(&root) {
                events.send(Locking::WaitsForWork);
                while operations.uses(&root) {
                    if stop.wait(CHECK) {
                        return;
                    }
                }
            }
            let job = Job::start(events::DRIVE_LOCK);
            search.let_go(&root);
            let news = ended(job, lock_now(&root));
            if news != Locking::Done {
                // The index let go of the drive, and it stays open.
                search.look_at_drives();
            }
            events.send(news);
        })
    }
}

fn ended(job: Job, result: Result<(), ShellError>) -> Locking {
    match result {
        Ok(()) => {
            job.done(None);
            Locking::Done
        }
        // Dropping the job logs that it was cancelled.
        Err(ShellError::Cancelled) => Locking::Cancelled,
        Err(error) => {
            job.failed(error.code());
            Locking::Failed(error.code())
        }
    }
}

/// Tests must never open the windows of Windows, nor change a real drive.
fn unlock_now(root: &Path) -> Result<(), ShellError> {
    if cfg!(test) { Err(ShellError::Cancelled) } else { unlock(root) }
}

fn lock_now(root: &Path) -> Result<(), ShellError> {
    if cfg!(test) { Err(ShellError::Failed) } else { lock(root) }
}

#[cfg(test)]
#[path = "../tests/unit/bitlocker.rs"]
mod tests;
