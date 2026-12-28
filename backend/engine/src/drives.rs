//! Drives and other places in the sidebar, and quick questions about places.

mod folders;

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use backend_core::{
    items::ItemKind,
    logs::{Job, events},
    navigation::{is_remote, nearest_folder, server_name},
};
use backend_system::{
    drives::{linux_permissions, list_drives, list_mounted, space, watch_drives, watch_linux_systems},
    folders::long_path,
    network::is_far,
};

pub use backend_system::drives::{Drive, DriveKind, DriveState, Permissions, Space, Volume, linux_path, linux_root};

use crate::{Cancel, Events, Running, archives::Archives, far::within, remote::places};
pub use folders::Inside;
pub(crate) use folders::first_folders_in;
use folders::folders_in;

/// Another PC that needs longer to say what is at a path is shown as slow.
const FAR_LIMIT: Duration = Duration::from_secs(1);

/// The drives of this PC.
#[derive(Clone)]
pub struct Drives(Archives);

/// What is at a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// Also an archive, and a folder in one.
    Folder,
    File,
    /// A file in an archive. Other apps cannot open it before it is taken out.
    Packed,
    /// Nothing. `nearest` is the closest folder above it that is still there.
    Gone {
        nearest: Option<PathBuf>,
    },
}

impl Drives {
    pub(crate) fn new(archives: &Archives) -> Self {
        Self(archives.clone())
    }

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

    /// Sends the names of the Linux systems on this PC, and again when one comes or goes. None is started for this.
    pub fn watch_linux(&self) -> io::Result<Running<Vec<String>>> {
        Running::start("linux systems", |events, cancel| {
            if let Ok(stop) = cancel.signal() {
                watch_linux_systems(&stop, &mut |systems| _ = events.send(systems));
            }
        })
    }

    /// Who may do what with an item on a server or in a Linux system. Sends nothing for all others.
    pub fn permissions(&self, path: PathBuf) -> io::Result<Running<Permissions>> {
        Running::start("permissions", move |events, _| {
            if let Some(permissions) = permissions(&path) {
                events.send(permissions);
            }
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
        let archives = self.0.clone();
        Running::start("look", move |events, cancel| {
            for path in paths {
                // Opening it tells the user more than waiting for a PC that is silent.
                let found = if is_far(&path) {
                    let (asked, archives, cancel) = (path.clone(), archives.clone(), cancel.clone());
                    within(FAR_LIMIT, move || find(&asked, &archives, &cancel)).unwrap_or(Found::Folder)
                } else {
                    find(&path, &archives, cancel)
                };
                if cancel.is_stopped() || !events.send((path, found)) {
                    return;
                }
            }
        })
    }

    /// The folders inside `folder`, for the menus of the address bar. The error is a short code.
    pub fn folders_in(&self, folder: PathBuf, show_hidden: bool) -> io::Result<Running<Result<Inside, &'static str>>> {
        let archives = self.0.clone();
        Running::start("folders in", move |events, cancel| {
            if let Some(answer) = first_folders_in(&folder, show_hidden, &archives, cancel).transpose() {
                events.send(answer);
            }
        })
    }

    /// All folders inside `folder`, for the tree. The error is a short code.
    pub fn all_folders_in(
        &self,
        folder: PathBuf,
        show_hidden: bool,
    ) -> io::Result<Running<Result<Vec<PathBuf>, &'static str>>> {
        let archives = self.0.clone();
        Running::start("tree", move |events, cancel| {
            let job = Job::start(events::TREE_EXPAND);
            match folders_in(usize::MAX, &folder, show_hidden, &archives, cancel) {
                Ok(Some(inside)) => {
                    job.done(Some(inside.folders.len() as u64));
                    events.send(Ok(inside.folders));
                }
                // Cancelled, so nobody waits for an answer.
                Ok(None) => {}
                Err(code) => {
                    job.failed(code);
                    events.send(Err(code));
                }
            }
        })
    }
}

/// Who may do what with an item, when it is on a server or in a Linux system that says so.
fn permissions(path: &Path) -> Option<Permissions> {
    if is_remote(path) {
        let mode = places::look(path).ok()??.mode?;
        return Some(Permissions { mode, owner: None, group: None });
    }
    linux_permissions(path).ok()?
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

pub(crate) fn find(path: &Path, archives: &Archives, cancel: &Cancel) -> Found {
    if is_remote(path) {
        return match places::look(path) {
            Ok(Some(entry)) if entry.kind == ItemKind::File => Found::File,
            Ok(None) => Found::Gone { nearest: nearest_folder(path, places::is_folder) },
            _ => Found::Folder,
        };
    }
    if server_name(path).is_some() {
        return Found::Folder;
    }
    let stopped = || cancel.is_stopped();
    if let Some(place) = archives.split(path) {
        // The archive itself counts as a folder also when it is damaged. Opening it tells the user the reason.
        if place.inside.is_empty() || archives.is_folder(path, &stopped) {
            return Found::Folder;
        }
        let packed = archives
            .locate(path, false, &stopped)
            .and_then(|place| Ok(archives.contents(&place.file, &stopped)?.item(&place.inside).is_some()));
        match packed {
            Ok(true) => return Found::Packed,
            Ok(false) => {
                let is_folder = |folder: &Path| folder.is_dir() || archives.is_folder(folder, &stopped);
                return Found::Gone { nearest: nearest_folder(path, is_folder) };
            }
            Err(_) => return Found::Folder,
        }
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

#[cfg(test)]
#[path = "../tests/unit/drives.rs"]
mod tests;
