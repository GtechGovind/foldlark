//! Reads how things are on the disk, without changing or downloading anything.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, Metadata},
    io::{ErrorKind, Read},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use backend_core::{
    items::{ItemKind, ItemPath},
    navigation::is_remote,
    operations::{Stamp, Step, danger::ProtectedPlaces, undo::Facts},
};
use backend_system::{folders::long_path, operations::OperationError};
use plugin_api::remote::Entry;

use super::seen::Seen;
use crate::remote::places;

/// Reading such a file would download it: offline, recall on open, recall on data access.
const CLOUD_ONLY: u32 = 0x1000 | 0x4_0000 | 0x40_0000;
/// Counting for a question ends after this, so the user never waits long for it. Up to [`MANY`] it goes on.
const COUNT_LIMIT: Duration = Duration::from_secs(3);
const REMOTE_LIMIT: Duration = Duration::from_secs(10);
/// The danger check wants to know whether there are more items than this.
pub const MANY: u64 = 1_000;
/// Deeper than this is no real folder, but a server that plays with us.
const DEEPEST: usize = 256;

pub type Looked = Result<Option<Stamp>, OperationError>;

/// How the item at `path` looks, or `None` when nothing is there. For a folder only that it is one.
pub fn look(path: &Path) -> Looked {
    if is_remote(path) {
        return Ok(places::look(path)?.as_ref().map(places::stamp));
    }
    Ok(metadata(path)?.map(|data| quick_stamp(&data)))
}

/// Like [`look`], with the size and newest date of everything inside a folder. Not on a server, where that would
/// take a question for each folder.
pub fn look_inside(path: &Path) -> Looked {
    if is_remote(path) {
        return look(path);
    }
    let Some(data) = metadata(path)? else { return Ok(None) };
    let mut stamp = quick_stamp(&data);
    if stamp.kind == ItemKind::Folder {
        stamp.modified = None;
        let mut folders = vec![exact(path)?];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder)? {
                let entry = entry?;
                let data = entry.metadata()?;
                if data.is_dir() {
                    folders.push(entry.path());
                } else {
                    stamp.size += data.len();
                    stamp.modified = stamp.modified.max(data.modified().ok());
                }
            }
        }
    }
    Ok(Some(stamp))
}

/// What [`backend_core::operations::undo`] needs to know about `step`.
pub fn facts(step: &Step, seen: &mut Seen) -> Result<Facts, OperationError> {
    let mut source = |path| match step {
        // Its content decides whether newer work would be lost, or whether a copy is complete.
        Step::Copy { .. } | Step::Recycle { .. } => seen.look_inside(path),
        _ => seen.look(path),
    };
    let source = step.source().map(&mut source).transpose()?.flatten();
    let mut target = |path| if matches!(step, Step::Copy { .. }) { seen.look_inside(path) } else { seen.look(path) };
    let target = step.target().map(&mut target).transpose()?.flatten();
    let folder = step.target().and_then(Path::parent);
    Ok(Facts {
        source,
        target,
        target_folder: match folder {
            Some(folder) => seen.look(folder)?.is_some_and(|stamp| stamp.kind == ItemKind::Folder),
            None => false,
        },
    })
}

/// True when reading the file would download it.
pub fn is_cloud_only(data: &Metadata) -> bool {
    data.file_attributes() & CLOUD_ONLY != 0
}

/// True when nothing is at `path`, and its drive is there to say so.
pub fn is_gone(path: &Path) -> bool {
    matches!(look(path), Ok(None)) && drive_is_there(path)
}

/// `items` without those inside another chosen folder: they go with it. Each item only once.
pub fn without_nested(mut items: Vec<ItemPath>) -> Vec<ItemPath> {
    let all: HashSet<ItemPath> = items.iter().cloned().collect();
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.clone()) && !item.ancestors().skip(1).any(|folder| all.contains(folder)));
    items
}

/// True when the drive or share of `path` answers. Then "not found" really means that it is gone.
pub fn drive_is_there(path: &Path) -> bool {
    path.ancestors().last().is_some_and(|root| matches!(look(root), Ok(Some(_))))
}

/// The names of all items in `folder`, sorted so that the work has a steady order.
pub fn children(folder: &Path) -> Result<Vec<ItemPath>, OperationError> {
    let mut names = Vec::new();
    if is_remote(folder) {
        names.extend(places::entries(folder)?.into_iter().map(|entry| PathBuf::from(entry.name)));
        names.sort();
        return Ok(names);
    }
    for entry in fs::read_dir(exact(folder)?)? {
        names.push(PathBuf::from(entry?.file_name()));
    }
    names.sort();
    Ok(names)
}

/// True when `folder` holds nothing but folders, at any depth.
pub fn only_folders(folder: &Path) -> bool {
    if is_remote(folder) {
        let mut folders = vec![(folder.to_owned(), 0)];
        while let Some((folder, depth)) = folders.pop() {
            let is_folder = |entry: &Entry| places::stamp(entry).kind == ItemKind::Folder;
            match places::entries(&folder) {
                Ok(inside) if depth < DEEPEST && inside.iter().all(is_folder) => {
                    folders.extend(inside.iter().map(|entry| (folder.join(&entry.name), depth + 1)));
                }
                _ => return false,
            }
        }
        return true;
    }
    matches!(look_inside(folder), Ok(Some(Stamp { kind: ItemKind::Folder, size: 0, modified: None })))
}

/// Removes a folder that holds only folders. Windows refuses each one that is not empty, so no file can be lost.
pub fn remove_empty(folder: &Path) -> Result<(), OperationError> {
    let mut folders = vec![folder.to_owned()];
    let mut at = 0;
    while let Some(folder) = folders.get(at).cloned() {
        folders.extend(children(&folder)?.into_iter().map(|name| folder.join(name)));
        at += 1;
    }
    // What is inside goes before its folder.
    for folder in folders.iter().rev() {
        fs::remove_dir(exact(folder)?)?;
    }
    Ok(())
}

/// True when both files have the same bytes. When in doubt, or when a file is on a server or only in the cloud, it
/// says no: nothing is downloaded for this.
pub fn is_identical(one: &Path, other: &Path, stopped: &dyn Fn() -> bool) -> bool {
    let open = |path: &Path| {
        if is_remote(path) {
            return None;
        }
        let data = metadata(path).ok()??;
        (!is_cloud_only(&data)).then(|| File::open(exact(path).ok()?).ok()).flatten()
    };
    let (Some(mut one), Some(mut other)) = (open(one), open(other)) else { return false };
    let (mut left, mut right) = (Vec::new(), Vec::new());
    while !stopped() {
        left.clear();
        right.clear();
        let read = |file: &mut File, to: &mut Vec<u8>| file.by_ref().take(1 << 20).read_to_end(to).ok();
        let (Some(length), Some(_)) = (read(&mut one, &mut left), read(&mut other, &mut right)) else { return false };
        if left != right {
            return false;
        }
        if length == 0 {
            return true;
        }
    }
    false
}

/// True when both paths lead to one item, also through a link or another way to write it.
pub fn is_same_place(one: &Path, other: &Path) -> bool {
    one == other || matches!((fs::canonicalize(one), fs::canonicalize(other)), (Ok(one), Ok(other)) if one == other)
}

/// `path` with links and short names resolved. A link itself stays, because work is done on the link.
pub fn real(path: &Path) -> ItemPath {
    if is_remote(path) {
        return path.to_owned();
    }
    let is_link = fs::symlink_metadata(path).is_ok_and(|data| data.is_symlink());
    let resolved = match (is_link, path.parent(), path.file_name()) {
        (true, Some(folder), Some(name)) => fs::canonicalize(folder).map(|folder| folder.join(name)),
        _ => fs::canonicalize(path),
    };
    resolved.unwrap_or_else(|_| path.to_owned())
}

/// [`real`] for many items. Each folder is resolved once, because that takes Windows longest.
pub fn all_real(items: &[ItemPath]) -> Vec<ItemPath> {
    let mut folders: HashMap<&Path, ItemPath> = HashMap::new();
    let mut resolved = Vec::with_capacity(items.len());
    for item in items {
        resolved.push(match (item.parent(), item.file_name()) {
            // Only a name with this letter can be a short one, such as `PROGRA~1`.
            (Some(folder), Some(name)) if !name.as_encoded_bytes().contains(&b'~') => {
                folders.entry(folder).or_insert_with(|| real_folder(folder)).join(name)
            }
            _ => real(item),
        });
    }
    resolved
}

fn real_folder(folder: &Path) -> ItemPath {
    if is_remote(folder) {
        return folder.to_owned();
    }
    fs::canonicalize(folder).unwrap_or_else(|_| folder.to_owned())
}

/// How much is about to be deleted.
#[derive(Default)]
pub struct Count {
    pub items: u64,
    pub bytes: u64,
    pub all: bool,
}

/// Counts `items` and everything inside, up to `most`. Above [`MANY`] only for a few seconds.
pub fn count(items: &[ItemPath], most: u64, stopped: &dyn Fn() -> bool) -> Count {
    let started = Instant::now();
    let (on_servers, items): (Vec<_>, Vec<_>) = items.iter().cloned().partition(|item| is_remote(item));
    let mut count = Count { items: items.len() as u64, bytes: 0, all: true };
    if !on_servers.is_empty() {
        // Each folder is a question, so this may take long.
        match places::count(&on_servers, &|| stopped() || started.elapsed() > REMOTE_LIMIT) {
            Ok((items, bytes)) => (count.items, count.bytes) = (count.items + items, bytes),
            Err(_) => (count.items, count.all) = (count.items + on_servers.len() as u64, false),
        }
    }
    let mut folders = Vec::new();
    let mut add = |count: &mut Count, path: PathBuf, data: std::io::Result<Metadata>| match data {
        Ok(data) if data.is_dir() => folders.push(path),
        Ok(data) => count.bytes += data.len(),
        Err(_) => count.all = false,
    };
    for item in &items {
        add(&mut count, item.clone(), exact(item).map_or(Err(ErrorKind::InvalidInput.into()), fs::symlink_metadata));
    }
    while let Some(folder) = folders.pop() {
        if count.items > most || count.items > MANY && started.elapsed() > COUNT_LIMIT || stopped() {
            count.all = false;
            break;
        }
        // A folder we may not read is still counted as one item.
        let entries = exact(&folder).ok().and_then(|folder| fs::read_dir(folder).ok());
        count.all &= entries.is_some();
        for entry in entries.into_iter().flatten().flatten() {
            count.items += 1;
            match entry.metadata() {
                Ok(data) if data.is_dir() => folders.push(entry.path()),
                Ok(data) => count.bytes += data.len(),
                Err(_) => count.all = false,
            }
        }
    }
    count
}

/// The folders that need a second yes. Windows tells every program these places when it starts.
pub fn protected_places() -> ProtectedPlaces {
    let places = |names: &[&str]| -> Vec<ItemPath> {
        names.iter().filter_map(std::env::var_os).map(|place| real(Path::new(&place))).collect()
    };
    let mut user = places(&["USERPROFILE", "PUBLIC", "OneDrive", "APPDATA", "LOCALAPPDATA"]);
    for home in places(&["USERPROFILE", "OneDrive"]) {
        let known = ["Desktop", "Documents", "Downloads", "Music", "Pictures", "Videos"];
        user.extend(known.iter().map(|name| real(&home.join(name))));
    }
    // The other people on this PC.
    if let Some(all) = places(&["USERPROFILE"]).first().and_then(|home| home.parent()) {
        user.extend(children(all).unwrap_or_default().iter().map(|name| all.join(name)));
    }
    ProtectedPlaces {
        system: places(&["SystemRoot"]),
        programs: places(&["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData"]),
        user,
    }
}

fn metadata(path: &Path) -> Result<Option<Metadata>, OperationError> {
    match fs::symlink_metadata(exact(path)?) {
        Ok(data) => Ok(Some(data)),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Links count as files: they are one small item, and nothing behind them may be touched.
fn quick_stamp(data: &Metadata) -> Stamp {
    let kind = if data.is_dir() { ItemKind::Folder } else { ItemKind::File };
    let size = if data.is_dir() { 0 } else { data.len() };
    Stamp { kind, size, modified: data.modified().ok() }
}

/// Without this, Windows would look at `a` when asked for `a.`.
fn exact(path: &Path) -> Result<PathBuf, OperationError> {
    long_path(path).map_err(|_| OperationError::BadName)
}
