//! Looks for trouble before a copy starts: room on the drive, files that are too large, names, and busy files.

use std::{
    fs::File,
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use backend_core::items::ItemPath;
use backend_system::{
    drives::{Speed, WorkDrive, space, work_drive},
    folders::long_path,
    operations::OperationError,
};

use super::{Failure, look, talk::Talk};

/// From here on a copy takes long enough that trouble at the end would be a nuisance.
const BIG_ITEMS: usize = 500;
const BIG_BYTES: u64 = 1 << 30;
/// The longest path that Windows can hold, with some space for the name while the file is on its way.
const LONGEST: usize = 32_700;
/// Every file is opened for a moment, which goes well side by side.
const THREADS: usize = 8;
/// Other programs may do with a file what they like while we look.
const SHARE_ALL: u32 = 7;

/// What will not work, known before anything is written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trouble {
    /// The room that is needed and the room there is, when it is too little.
    pub room: Option<(u64, u64)>,
    /// Files that cannot be read or written as they are.
    pub items: Vec<Failure>,
}

impl Trouble {
    pub fn is_none(&self) -> bool {
        self.room.is_none() && self.items.is_empty()
    }
}

struct Entry {
    from: PathBuf,
    to: PathBuf,
    size: u64,
}

/// Checks a copy of `items`, or a move to another drive. A move on one drive needs nothing.
pub fn trouble(items: &[(ItemPath, ItemPath)], moving: bool, talk: &Talk) -> Trouble {
    let mut trouble = Trouble::default();
    let drives = items.first().and_then(|(from, to)| Some((work_drive(from)?, work_drive(to)?)));
    // Without an answer about the drives the copy itself tells what is wrong.
    let Some((source, target)) = drives.filter(|(from, to)| !moving || from.root != to.root) else { return trouble };
    let mut files = Vec::new();
    let mut there = 0;
    for (from, to) in items {
        collect(from, to, &mut files, talk);
        // What an earlier try brought needs no room any more.
        there += look::look_inside(to).ok().flatten().map_or(0, |known| known.size);
    }
    if talk.stopped() {
        return trouble;
    }
    let bytes = files.iter().map(|file| file.size).sum::<u64>();
    let is_clone = source.root == target.root && target.clones();
    if let Some(space) = items.first().and_then(|(_, to)| space(to.parent()?).ok())
        && !is_clone
        && bytes.saturating_sub(there) > space.free
    {
        trouble.room = Some((bytes.saturating_sub(there), space.free));
    }
    let mut found: Vec<(usize, &'static str)> =
        files.iter().enumerate().filter_map(|(at, file)| Some((at, will_fail(file, &target)?))).collect();
    if files.len() >= BIG_ITEMS || bytes >= BIG_BYTES {
        found.extend(unreadable(&files, &source, talk));
        found.sort_unstable_by_key(|(at, _)| *at);
        found.dedup_by_key(|(at, _)| *at);
    }
    let failure = |(at, code): (usize, _)| {
        let Entry { from, to, .. } = &files[at];
        Failure { path: from.clone(), to: Some(to.clone()), code }
    };
    trouble.items = found.into_iter().map(failure).collect();
    trouble
}

/// All files in `from`. What cannot be read shows up in the copy itself.
fn collect(from: &Path, to: &Path, files: &mut Vec<Entry>, talk: &Talk) {
    let mut left = vec![(from.to_owned(), to.to_owned())];
    let Ok(Some(first)) = look::look(from) else { return };
    if first.kind == backend_core::items::ItemKind::File {
        return files.push(Entry { from: from.into(), to: to.into(), size: first.size });
    }
    while let Some((from, to)) = left.pop() {
        if talk.stopped() {
            return;
        }
        let entries = long_path(&from).ok().and_then(|folder| folder.read_dir().ok());
        for entry in entries.into_iter().flatten().flatten() {
            let Ok(data) = entry.metadata() else { continue };
            let (from, to) = (from.join(entry.file_name()), to.join(entry.file_name()));
            if data.is_dir() {
                left.push((from, to));
            } else if !look::is_cloud_only(&data) && !data.is_symlink() {
                files.push(Entry { from, to, size: data.len() });
            }
        }
    }
}

fn will_fail(file: &Entry, target: &WorkDrive) -> Option<&'static str> {
    if file.size > target.largest_file {
        return Some(OperationError::FileTooLarge.code());
    }
    let is_long = file.to.as_os_str().len() > LONGEST && file.to.as_os_str().encode_wide().count() > LONGEST;
    is_long.then(|| OperationError::PathTooLong.code())
}

/// Files that another app holds, or that the user may not read.
fn unreadable(files: &[Entry], source: &WorkDrive, talk: &Talk) -> Vec<(usize, &'static str)> {
    let (next, found) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    let stop = AtomicUsize::new(0);
    let look = || {
        while stop.load(Ordering::Relaxed) == 0 {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(file) = files.get(at) else { return };
            let Ok(path) = long_path(&file.from) else { continue };
            let opened = File::options().read(true).share_mode(SHARE_ALL).open(path);
            let reason = opened.err().map(OperationError::from);
            if let Some(reason @ (OperationError::InUse | OperationError::AccessDenied)) = reason {
                found.lock().unwrap_or_else(PoisonError::into_inner).push((at, reason.code()));
            }
        }
    };
    let count = if source.speed == Speed::Slow { 1 } else { THREADS };
    thread::scope(|scope| {
        let threads: Vec<_> = (0..count)
            .filter_map(|_| thread::Builder::new().name("check files".into()).spawn_scoped(scope, look).ok())
            .collect();
        while threads.iter().any(|thread| !thread.is_finished()) {
            stop.store(usize::from(talk.stopped()), Ordering::Relaxed);
            thread::sleep(std::time::Duration::from_millis(2));
        }
    });
    found.into_inner().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
#[path = "../../tests/unit/operations/check.rs"]
mod tests;
