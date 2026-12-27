//! Tells when something in an open folder changes.

use super::{
    FolderError,
    joined::Joined,
    listener::Listener,
    path::{long_path, open_folder},
};
use backend_core::{
    items::Item,
    logs::{Job, events},
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;

/// Changes this close together arrive as one update. Leaves half of the 200 ms goal for drawing.
const JOIN: Duration = Duration::from_millis(100);
/// How often we check whether to stop, and whether the folder was moved.
const CHECK: Duration = Duration::from_millis(50);

/// What must happen to a listed folder to make it current again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    /// Each name appears once, in its newest state. Apply them in this order.
    Changes(Vec<Change>),
    /// Too much happened to follow. List the folder again.
    ListAgain,
}

/// One row to change. A row with that name may already be there: replace it, never show it twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Added(Item),
    Changed(Item),
    Renamed {
        from: String,
        to: Item,
    },
    /// The name may never have been shown. Ignore it then.
    Removed(String),
}

/// A folder being watched. Changes are kept from `open` on, so open it, list the folder, then `run`.
///
/// Stays on one thread, because Windows ends the watch when the thread that opened it ends.
pub struct FolderWatch {
    path: PathBuf,
    listener: Listener,
    job: Job,
}

impl FolderWatch {
    /// Starts keeping changes. Logs `folder.watch`, so the caller must not.
    pub fn open(folder: &Path) -> Result<Self, FolderError> {
        let job = Job::start(events::FOLDER_WATCH);
        match long_path(folder).and_then(|path| Ok((Listener::open(&path)?, path))) {
            Ok((listener, path)) => Ok(Self { path, listener, job }),
            Err(error) => {
                job.failed(error.code());
                Err(error)
            }
        }
    }

    /// Sends updates until `stopped`. `NotFound` means the folder was deleted, moved or renamed.
    pub fn run(self, stopped: &dyn Fn() -> bool, on_update: &mut dyn FnMut(Update)) -> Result<(), FolderError> {
        let Self { path, listener, job } = self;
        let mut updates = 0;
        let ended = follow(listener, &path, stopped, &mut |update| {
            // Only the first is logged. Watching the log's own folder would otherwise never end.
            if updates == 0 {
                let count = if let Update::Changes(changes) = &update { changes.len() } else { 1 };
                job.step(".changed", Some(count as u64));
            }
            updates += 1;
            on_update(update);
        });
        // Windows reports a deleted folder as "access denied". Looking again gives the real reason.
        let ended = ended.map_err(|error| match open_folder(&path, FILE_FLAGS_AND_ATTRIBUTES(0)) {
            Err(reason) => reason,
            // The watched folder is gone. This is a new one with the same name.
            Ok(_) if error == FolderError::AccessDenied => FolderError::NotFound,
            Ok(_) => error,
        });
        match ended {
            // A deleted folder is a normal end of watching it.
            Ok(()) | Err(FolderError::NotFound) => job.done(Some(updates)),
            Err(error) => job.failed(error.code()),
        }
        ended
    }
}

/// Takes the listener, because a deleted folder may keep existing until its handle is closed.
fn follow(
    mut listener: Listener,
    folder: &Path,
    stopped: &dyn Fn() -> bool,
    on_update: &mut dyn FnMut(Update),
) -> Result<(), FolderError> {
    let mut joined = Joined::default();
    let mut send_at = None;
    while !stopped() {
        let wait = send_at.map_or(CHECK, |at: Instant| at.saturating_duration_since(Instant::now()).min(CHECK));
        if listener.wait(wait, &mut joined)? {
            send_at.get_or_insert_with(|| Instant::now() + JOIN);
        } else if listener.was_moved() {
            return Err(FolderError::NotFound);
        }
        if send_at.is_some_and(|at| at <= Instant::now()) {
            send_at = None;
            if let Some(update) = std::mem::take(&mut joined).into_update(folder, stopped) {
                on_update(update);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
