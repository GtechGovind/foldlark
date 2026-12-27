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
};

use backend_core::{
    items::{Item, ItemKind, SortOrder, sort_items},
    navigation::nearest_folder,
};
use backend_system::{
    drives::{list_drives, space, watch_drives},
    folders::{FolderError, long_path},
};

pub use backend_system::drives::{Drive, DriveKind, DriveState, Space, Volume};

use crate::{Cancel, Events, Running};

/// A menu with more folders than this is of no use to anyone.
const MOST_FOLDERS: usize = 200;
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
            let known = Mutex::new(Vec::new());
            let round = AtomicUsize::new(0);
            thread::scope(|scope| {
                watch_drives(&|| cancel.is_stopped(), &mut || {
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
                let found = find(&path);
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
mod tests {
    use super::*;

    /// A folder of its own under the system temp folder, removed at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(test: &str) -> Self {
            let path = std::env::temp_dir().join(format!("drives-test-{test}-{}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_look_tells_folders_files_and_the_nearest_folder_of_what_is_gone() {
        let folder = Folder::new("look");
        let file = folder.0.join("file.txt");
        fs::write(&file, "test").unwrap();
        let gone = folder.0.join(r"gone\deeper");
        let running = Drives.look(vec![folder.0.clone(), file, gone, "not a full path".into()]).unwrap();
        let found: Vec<Found> = std::iter::from_fn(|| running.next_blocking()).map(|(_, found)| found).collect();
        let nearest = Some(folder.0.clone());
        assert_eq!(found, [Found::Folder, Found::File, Found::Gone { nearest }, Found::Gone { nearest: None }]);
    }

    #[test]
    fn folders_are_sorted_and_files_left_out() {
        let folder = Folder::new("inside");
        for name in ["b10", "B2", "a"] {
            fs::create_dir(folder.0.join(name)).unwrap();
        }
        fs::write(folder.0.join("file"), "test").unwrap();
        let inside = Drives.folders_in(folder.0.clone(), false).unwrap().next_blocking().unwrap().unwrap();
        assert_eq!(inside.folders, ["a", "B2", "b10"].map(|name| folder.0.join(name)));
        assert!(!inside.has_more);
        let gone = Drives.folders_in(folder.0.join("gone"), false).unwrap().next_blocking();
        assert_eq!(gone, Some(Err("not_found")));
    }

    #[test]
    fn a_long_list_of_folders_is_cut() {
        let folder = Folder::new("many");
        for number in 0..=MOST_FOLDERS {
            fs::create_dir(folder.0.join(number.to_string())).unwrap();
        }
        let inside = folders_in(&folder.0, false, &Cancel::default()).unwrap().unwrap();
        assert_eq!((inside.folders.len(), inside.has_more), (MOST_FOLDERS, true));
        assert_eq!(
            folders_in(&folder.0, false, &{
                let cancel = Cancel::default();
                cancel.stop();
                cancel
            }),
            Ok(None)
        );
    }

    #[test]
    fn a_drive_keeps_its_name_while_it_is_asked_again() {
        let drive = |letter: char, state| Drive { root: format!(r"{letter}:\").into(), kind: DriveKind::Fixed, state };
        let volume = Volume { name: "Work".into(), file_system: "NTFS".into(), space: Space::default() };
        let ready = drive('D', DriveState::Ready(volume));
        let mut drives = vec![ready.clone()];
        merge(&mut drives, Drive { kind: DriveKind::Unknown, ..drive('D', DriveState::Waiting) });
        merge(&mut drives, drive('C', DriveState::Waiting));
        assert_eq!(drives, [drive('C', DriveState::Waiting), ready]);
        merge(&mut drives, drive('D', DriveState::NotAnswering));
        assert_eq!(drives[1].state, DriveState::NotAnswering);
    }

    #[test]
    fn the_drives_of_this_pc_arrive_and_the_watch_ends_when_dropped() {
        let running = Drives.watch().unwrap();
        let system = PathBuf::from(format!(r"{}\", std::env::var("SystemDrive").unwrap()));
        loop {
            let drives = running.next_blocking().unwrap();
            if drives.iter().any(|drive| drive.root == system && matches!(drive.state, DriveState::Ready(_))) {
                break;
            }
        }
        let space = Drives.space(system).unwrap().next_blocking().unwrap();
        assert!(space.free > 0 && space.free < space.total);
    }
}
