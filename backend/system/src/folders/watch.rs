//! Tells when something in an open folder changes.

use super::{
    FolderError,
    joined::Joined,
    listener::Listener,
    notice::Notice,
    path::{long_path, open_folder},
};
use crate::signal::{Signal, wait_any};
use backend_core::{
    items::Item,
    logs::{Job, events},
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES};

/// Changes this close together arrive as one update. Leaves half of the 200 ms goal for drawing.
const JOIN: Duration = Duration::from_millis(100);
/// Where Windows does not tell us about the folder above, we look this often whether ours was moved.
const LOOK: Duration = Duration::from_secs(5);
/// How long a drive that someone ejects is left alone. If it is still there after that, it stayed.
const AWAY: Duration = Duration::from_secs(3);

/// What must happen to a listed folder to make it current again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    /// Each name appears once, in its newest state. Apply them in this order.
    Changes(Vec<Change>),
    /// The same for folders inside this one, each with its path from here. The folder itself is not in it.
    Below(Vec<(PathBuf, Change)>),
    /// Too much happened to follow. List the folder again.
    ListAgain,
}

/// One row to change. A row with that name may already be there: replace it, never show it twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Added(Item),
    Changed(Item),
    /// Another file has taken this name. It is a new row, so that nothing done to the old one touches it.
    Replaced(Item),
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
    /// Hears when a folder beside this one, or this one itself, gets another place.
    beside: Option<Notice>,
    listener: Listener,
    /// Tells what happens in the folders inside, and not in the folder itself.
    below: bool,
    job: Job,
}

impl FolderWatch {
    /// Starts keeping changes. Logs `folder.watch`, so the caller must not.
    pub fn open(folder: &Path) -> Result<Self, FolderError> {
        Self::start(folder, false)
    }

    /// The same for all folders inside `folder`, at any depth. It sends [`Update::Below`].
    pub fn open_below(folder: &Path) -> Result<Self, FolderError> {
        Self::start(folder, true)
    }

    fn start(folder: &Path, below: bool) -> Result<Self, FolderError> {
        let job = Job::start(events::FOLDER_WATCH);
        let opened = long_path(folder).and_then(|path| {
            let (beside, listener) = listen(&path, below)?;
            Ok((beside, listener, path))
        });
        match opened {
            Ok((beside, listener, path)) => Ok(Self { path, beside, listener, below, job }),
            Err(error) => {
                job.failed(error.code());
                Err(error)
            }
        }
    }

    /// Sends updates until `stop` is set. While changes keep coming, they are collected for at least
    /// `rest`, so a folder that takes long to show again is not shown again all the time. `NotFound` means the folder was deleted, moved or renamed.
    pub fn run(
        self,
        stop: &Signal,
        rest: &dyn Fn() -> Duration,
        on_update: &mut dyn FnMut(Update),
    ) -> Result<(), FolderError> {
        let Self { path, mut beside, mut listener, below, job } = self;
        let mut updates = 0;
        let mut tell = |update| {
            // Only the first is logged. Watching the log's own folder would otherwise never end.
            if updates == 0 {
                let count = match &update {
                    Update::Changes(changes) => changes.len(),
                    Update::Below(changes) => changes.len(),
                    Update::ListAgain => 1,
                };
                job.step(".changed", Some(count as u64));
            }
            updates += 1;
            on_update(update);
        };
        let ended = loop {
            match follow(listener, beside, &path, below, stop, rest, &mut tell) {
                Ok(End::Leaving) if !stop.wait(AWAY) => {}
                Ok(_) => break Ok(()),
                Err(error) => break Err(error),
            }
            match listen(&path, below) {
                Ok(again) => (beside, listener) = again,
                Err(error) => break Err(error),
            }
            tell(Update::ListAgain);
        };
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

fn listen(path: &Path, below: bool) -> Result<(Option<Notice>, Listener), FolderError> {
    // First, so that a move right after opening is heard too.
    let beside = path.parent().and_then(|above| Notice::of_folders(above).ok());
    Ok((beside, Listener::open(path, below)?))
}

/// Why following ended without an error.
enum End {
    Stopped,
    /// Someone ejects the drive. Nothing here is open on it any more.
    Leaving,
}

/// Takes the listeners, because a deleted folder may keep existing until its handle is closed.
fn follow(
    listener: Listener,
    beside: Option<Notice>,
    folder: &Path,
    below: bool,
    stop: &Signal,
    rest: &dyn Fn() -> Duration,
    on_update: &mut dyn FnMut(Update),
) -> Result<End, FolderError> {
    let leaving = listener.leaving();
    // What is made last goes first, and whoever ejects the drive waits until both of these are closed.
    let (beside, mut listener) = (beside, listener);
    let mut joined = Joined::default();
    let mut send_at: Option<Instant> = None;
    let mut sent_at: Option<Instant> = None;
    // The top folder of a drive cannot be moved.
    let look = (beside.is_none() && folder.parent().is_some()).then_some(LOOK);
    let asked = leaving.as_ref().map(|leaving| leaving.asked().handle());
    let handles = [Some(stop.handle()), Some(listener.arrived()), asked, beside.as_ref().map(Notice::handle)];
    let handles: Vec<HANDLE> = handles.into_iter().flatten().collect();
    loop {
        // Without news this sleeps, so an open folder costs nothing.
        match wait_any(&handles, send_at.map(|at| at.saturating_duration_since(Instant::now())).or(look)) {
            Some(0) => return Ok(End::Stopped),
            Some(2) if asked.is_some() => return Ok(End::Leaving),
            Some(1) => {
                listener.take(&mut joined)?;
                send_at.get_or_insert_with(|| {
                    let soon = Instant::now() + JOIN;
                    sent_at.map_or(soon, |sent| soon.max(sent + rest()))
                });
            }
            woken => {
                if let (Some(_), Some(beside)) = (woken, &beside) {
                    beside.listen_again();
                }
                if listener.was_moved() {
                    return Err(FolderError::NotFound);
                }
            }
        }
        if send_at.is_some_and(|at| at <= Instant::now()) {
            send_at = None;
            let joined = std::mem::take(&mut joined);
            let stopped = || stop.is_set();
            let update = if below { joined.into_below(folder, &stopped) } else { joined.into_update(folder, &stopped) };
            if let Some(update) = update {
                on_update(update);
            }
            sent_at = Some(Instant::now());
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/folders/watch.rs"]
mod tests;
