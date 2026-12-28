//! Drives and other places in the sidebar, and quick questions about places.

use std::{
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use backend_core::{
    items::{Item, ItemKind, SortOrder, sort_items},
    navigation::{nearest_folder, server_name},
};
use backend_system::{
    drives::{list_drives, list_mounted, space, watch_drives},
    folders::{FolderError, long_path},
    network::is_far,
};

pub use backend_system::drives::{Drive, DriveKind, DriveState, Space, Volume};

use crate::{Cancel, Events, Running, far::within};

/// A menu with more folders than this is of no use to anyone.
const MOST_FOLDERS: usize = 200;
/// Another PC that needs longer to say what is at a path is shown as slow.
const FAR_LIMIT: Duration = Duration::from_secs(1);
const HIDDEN: u32 = 0x2;
/// Also set on links to folders, which `is_dir` leaves out.
const DIRECTORY: u32 = 0x10;

/// The drives of this PC.
#[derive(Clone, Copy)]
pub struct Drives;

/// What is at a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Folder,
    File,
    /// Nothing. `nearest` is the closest folder above it that is still there.
    Gone {
        nearest: Option<PathBuf>,
    },
}

/// The folders inside a folder, sorted by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inside {
    pub folders: Vec<PathBuf>,
    /// There are more than the ones here.
    pub has_more: bool,
}

impl Drives {
    /// Sends all drives by letter, and again each time one answers, comes or goes.
    pub fn watch(&self) -> io::Result<Running<Vec<Drive>>> {
        Running::start("drives", |events, cancel| {
            // Without a signal Windows is out of memory, and the sidebar shows no drives.
            let Ok(stop) = cancel.signal() else { return };
            let known = Mutex::new(Vec::new());
            let round = AtomicUsize::new(0);
            thread::scope(|scope| {
                watch_drives(&stop, &mut || {
                    let this = round.fetch_add(1, Ordering::Relaxed) + 1;
                    let (known, round) = (&known, &round);
                    let stopped = move || cancel.is_stopped() || round.load(Ordering::Relaxed) != this;
                    // On its own thread, because a slow drive would delay the next notice. When Windows has no
                    // thread left, the next change tries again.
                    let _ = thread::Builder::new()
                        .name("list drives".into())
                        .spawn_scoped(scope, move || send_drives(known, events, &stopped));
                });
            });
        })
    }

    /// Sends the drives that open as a folder on another drive, and again each time one answers. Sends nothing when there
    /// are none.
    pub fn in_folders(&self) -> io::Result<Running<Vec<Drive>>> {
        Running::start("mounted drives", |events, cancel| {
            let mut known: Vec<Drive> = Vec::new();
            list_mounted(&|| cancel.is_stopped(), &mut |drive| {
                match known.iter_mut().find(|other| other.root == drive.root) {
                    Some(other) => *other = drive,
                    None => known.push(drive),
                }
                events.send(known.clone());
            });
        })
    }

    /// The space on the drive that holds `folder`. Sends nothing when it cannot be read.
    pub fn space(&self, folder: PathBuf) -> io::Result<Running<Space>> {
        Running::start("space", move |events, _| {
            if let Ok(space) = space(&folder) {
                events.send(space);
            }
        })
    }

    /// Says what is at each path, in the same order.
    pub fn look(&self, paths: Vec<PathBuf>) -> io::Result<Running<(PathBuf, Found)>> {
        Running::start("look", move |events, cancel| {
            for path in paths {
                // Opening it tells the user more than waiting for a PC that is silent.
                let asked = path.clone();
                let found = if is_far(&path) {
                    within(FAR_LIMIT, move || find(&asked)).unwrap_or(Found::Folder)
                } else {
                    find(&path)
                };
                if cancel.is_stopped() || !events.send((path, found)) {
                    return;
                }
            }
        })
    }

    /// The folders inside `folder`, for the menus of the address bar. The error is a short code.
    pub fn folders_in(&self, folder: PathBuf, show_hidden: bool) -> io::Result<Running<Result<Inside, &'static str>>> {
        Running::start("folders in", move |events, cancel| {
            if let Some(answer) = folders_in(&folder, show_hidden, cancel).transpose() {
                events.send(answer.map_err(|error| error.code()));
            }
        })
    }
}

fn send_drives(known: &Mutex<Vec<Drive>>, events: &Events<Vec<Drive>>, stopped: &dyn Fn() -> bool) {
    let mut seen: Vec<PathBuf> = Vec::new();
    let send = |change: &mut dyn FnMut(&mut Vec<Drive>)| {
        let mut drives = known.lock().unwrap_or_else(PoisonError::into_inner);
        // A newer round may have started while this one waited.
        if !stopped() {
            change(&mut drives);
            events.send(drives.clone());
        }
    };
    // The backend logs the error. Without drives the sidebar shows none.
    let _ = list_drives(stopped, &mut |drive| {
        // Every drive comes once before the first answer, so then we know which ones are gone.
        let first_answer = seen.contains(&drive.root);
        if !first_answer {
            seen.push(drive.root.clone());
        }
        send(&mut |drives| {
            if first_answer {
                drives.retain(|known| seen.contains(&known.root));
            }
            merge(drives, drive.clone());
        });
    });
}

/// Puts news about one drive in the list. While it is asked again it keeps its name, so the sidebar does not flicker.
fn merge(drives: &mut Vec<Drive>, news: Drive) {
    match drives.binary_search_by(|drive| drive.root.cmp(&news.root)) {
        Err(at) => drives.insert(at, news),
        Ok(at) if news.state != DriveState::Waiting => drives[at] = news,
        Ok(at) if news.kind != DriveKind::Unknown => drives[at].kind = news.kind,
        Ok(_) => {}
    }
}

fn find(path: &Path) -> Found {
    if server_name(path).is_some() {
        return Found::Folder;
    }
    let Ok(long) = long_path(path) else { return Found::Gone { nearest: None } };
    match fs::metadata(&long) {
        Ok(data) if data.is_dir() => Found::Folder,
        Ok(_) => Found::File,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let is_folder = |folder: &Path| long_path(folder).is_ok_and(|folder| folder.is_dir());
            Found::Gone { nearest: nearest_folder(path, is_folder) }
        }
        // It may well be there, such as without permission. Opening it tells the user the reason.
        Err(_) => Found::Folder,
    }
}

/// `None` when it was cancelled.
fn folders_in(folder: &Path, show_hidden: bool, cancel: &Cancel) -> Result<Option<Inside>, FolderError> {
    let mut items = Vec::new();
    let mut paths = Vec::new();
    for entry in fs::read_dir(long_path(folder)?)? {
        if cancel.is_stopped() {
            return Ok(None);
        }
        let entry = entry?;
        // Windows gives these together with the name, so no other call to the disk is made.
        let Ok(data) = entry.metadata() else { continue };
        let hidden = data.file_attributes() & HIDDEN != 0;
        if data.file_attributes() & DIRECTORY != 0 && (show_hidden || !hidden) {
            let name = entry.file_name();
            paths.push(folder.join(&name));
            items.push(Item {
                name: name.to_string_lossy().into_owned(),
                kind: ItemKind::Folder,
                size: 0,
                modified: None,
                hidden,
                system: false,
                cloud_only: false,
            });
        }
    }
    let sorted = sort_items(&items, SortOrder::default(), &|| cancel.is_stopped());
    Ok(sorted.map(|sorted| Inside {
        folders: sorted.iter().take(MOST_FOLDERS).map(|at| paths[*at].clone()).collect(),
        has_more: sorted.len() > MOST_FOLDERS,
    }))
}

#[cfg(test)]
#[path = "../tests/unit/drives.rs"]
mod tests;
