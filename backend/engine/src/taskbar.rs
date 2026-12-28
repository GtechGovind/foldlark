//! Keeps the app's icon on the taskbar up to date: folders on its right click, and how far the work is.

use std::{
    io,
    path::PathBuf,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    time::Duration,
};

use backend_core::items::ItemKind;
use backend_system::shell::{JumpGroup, set_jump_list, show_progress};

pub use backend_system::shell::TaskbarProgress;

use crate::{
    Running,
    home::{Home, is_same},
};

/// Going through folders asks for a new list each time. One is made when it gets quiet.
const REST: Duration = Duration::from_secs(2);
/// More do not fit on the screen.
const MOST_RECENT: usize = 10;

/// What the list on the icon shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JumpList {
    pub pinned: String,
    pub recent: String,
    /// The user wants to see folders used lately.
    pub has_recent: bool,
    /// Folders the user has taken off the list.
    pub without: Vec<PathBuf>,
}

/// The way to the icon. Dropping it ends its thread.
pub struct Taskbar(Sender<Ask>);

enum Ask {
    Progress(TaskbarProgress),
    List(JumpList),
}

impl Taskbar {
    /// `app` is the id that Windows knows the app by. Sends folders the user has taken off the list.
    pub fn start(app: &'static str, home: Home) -> io::Result<(Self, Running<Vec<PathBuf>>)> {
        let (ask, asked) = mpsc::channel();
        let running = Running::start("taskbar", move |events, _| {
            let mut waiting: Option<JumpList> = None;
            loop {
                // Without a list to make it sleeps.
                let next = match waiting {
                    Some(_) => asked.recv_timeout(REST),
                    None => asked.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                match next {
                    // The taskbar may be gone while File Explorer starts again. The next step shows it.
                    Ok(Ask::Progress(progress)) => _ = show_progress(progress),
                    Ok(Ask::List(list)) => waiting = Some(list),
                    Err(RecvTimeoutError::Timeout) => {
                        let Some(list) = waiting.take() else { continue };
                        // The old list stays when Windows does not take the new one.
                        if let Ok(removed) = set_jump_list(app, &groups(&home, &list))
                            && !removed.is_empty()
                        {
                            events.send(removed);
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        })?;
        Ok((Self(ask), running))
    }

    pub fn show(&self, progress: TaskbarProgress) {
        // The thread ends only with this.
        let _ = self.0.send(Ask::Progress(progress));
    }

    /// Makes the list again, once nothing else is asked for two seconds.
    pub fn list(&self, list: JumpList) {
        let _ = self.0.send(Ask::List(list));
    }
}

/// Pins first. A folder is there once.
fn groups(home: &Home, list: &JumpList) -> [JumpGroup; 2] {
    let is_wanted = |folder: &PathBuf| !list.without.contains(folder);
    let pins = home.pins().into_iter().filter(|pin| pin.kind == ItemKind::Folder).map(|pin| pin.path);
    let pins: Vec<PathBuf> = pins.filter(is_wanted).collect();
    // Home gives the pins too, which are there already.
    let recent = if list.has_recent { home.recent_folders(MOST_RECENT + pins.len()) } else { Vec::new() };
    let is_new = |folder: &PathBuf| is_wanted(folder) && !pins.iter().any(|pin| is_same(pin, folder));
    let recent = recent.into_iter().filter(is_new).take(MOST_RECENT).collect();
    [JumpGroup { title: list.pinned.clone(), folders: pins }, JumpGroup { title: list.recent.clone(), folders: recent }]
}

#[cfg(test)]
#[path = "../tests/unit/taskbar.rs"]
mod tests;
