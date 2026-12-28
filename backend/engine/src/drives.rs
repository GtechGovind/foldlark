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
    navigation::{is_remote, nearest_folder, server_name},
};
use backend_system::{
    drives::{linux_permissions, list_drives, list_mounted, space, watch_drives, watch_linux_systems},
    folders::{FolderError, long_path},
    network::is_far,
    operations::OperationError,
    shell::rules::Drives as ClosedDrives,
};

pub use backend_system::drives::{Drive, DriveKind, DriveState, Permissions, Space, Volume, linux_path, linux_root};

use crate::{Cancel, Events, Running, archives::Archives, far::within, remote::places};

/// A menu with more folders than this is of no use to anyone.
const MOST_FOLDERS: usize = 200;
/// Another PC that needs longer to say what is at a path is shown as slow.
const FAR_LIMIT: Duration = Duration::from_secs(1);
const HIDDEN: u32 = 0x2;
/// Also set on links to folders, which `is_dir` leaves out.
const DIRECTORY: u32 = 0x10;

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

/// The folders inside a folder, sorted by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inside {
    pub folders: Vec<PathBuf>,
    /// There are more than the ones here.
    pub has_more: bool,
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
            if archives.split(&folder).is_some() {
                let listed = archives.list(&folder, &|| cancel.is_stopped());
                events.send(listed.map(|(items, _)| packed_folders(&folder, items)));
                return;
            }
            if let Some(answer) = folders_in(&folder, show_hidden, cancel).transpose() {
                events.send(answer);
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

fn find(path: &Path, archives: &Archives, cancel: &Cancel) -> Found {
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

fn packed_folders(folder: &Path, mut items: Vec<Item>) -> Inside {
    items.retain(|item| item.kind == ItemKind::Folder);
    let sorted = sort_items(&items, SortOrder::default(), &|| false).unwrap_or_default();
    Inside {
        folders: sorted.iter().take(MOST_FOLDERS).map(|at| folder.join(&items[*at].name)).collect(),
        has_more: items.len() > MOST_FOLDERS,
    }
}

fn code(error: io::Error) -> &'static str {
    FolderError::from(error).code()
}

/// `None` when it was cancelled.
fn folders_in(folder: &Path, show_hidden: bool, cancel: &Cancel) -> Result<Option<Inside>, &'static str> {
    if is_remote(folder) {
        return remote_folders_in(folder, show_hidden, cancel);
    }
    if ClosedDrives::closed().have(folder) {
        return Err(FolderError::AccessDenied.code());
    }
    let mut items = Vec::new();
    let mut paths = Vec::new();
    for entry in fs::read_dir(long_path(folder).map_err(|error| error.code())?).map_err(code)? {
        if cancel.is_stopped() {
            return Ok(None);
        }
        let entry = entry.map_err(code)?;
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
    Ok(first_folders(&items, &paths, cancel))
}

fn remote_folders_in(folder: &Path, show_hidden: bool, cancel: &Cancel) -> Result<Option<Inside>, &'static str> {
    let mut items = Vec::new();
    let is_wanted = |item: &Item| item.kind == ItemKind::Folder && (show_hidden || !item.hidden);
    let mut take = |entries: Vec<_>| items.extend(entries.into_iter().map(places::item).filter(is_wanted));
    match places::list(folder, &|| cancel.is_stopped(), &mut take) {
        Err(OperationError::Cancelled) => return Ok(None),
        other => other.map_err(|error| error.code())?,
    }
    let paths: Vec<_> = items.iter().map(|item| folder.join(&item.name)).collect();
    Ok(first_folders(&items, &paths, cancel))
}

fn first_folders(items: &[Item], paths: &[PathBuf], cancel: &Cancel) -> Option<Inside> {
    let sorted = sort_items(items, SortOrder::default(), &|| cancel.is_stopped())?;
    Some(Inside {
        folders: sorted.iter().take(MOST_FOLDERS).map(|at| paths[*at].clone()).collect(),
        has_more: sorted.len() > MOST_FOLDERS,
    })
}

#[cfg(test)]
#[path = "../tests/unit/drives.rs"]
mod tests;
