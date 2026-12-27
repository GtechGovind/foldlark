//! Keeps one drive right: load the saved names, scan, then follow every change.
//! This thread is the only one that changes the drive's names.

use std::{
    collections::BTreeMap,
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::Receiver,
    },
    thread,
    time::{Duration, Instant},
};

use backend_core::{
    logs::{Job, events},
    search::small_letter,
};
use rayon::ThreadPool;

use crate::{
    drive::{Drive, Message},
    list::{CLOSED, ListError, long_names},
    names::{Names, ROOT},
    read,
    refresh::Refresh,
    snapshot,
    watch::{Change, Heard, watch},
    write,
};

/// Changes are collected this long before they are applied together. The promise is 2 seconds.
const COLLECT: Duration = Duration::from_millis(500);
/// Erased entries that are worth packing the lists for.
const MANY_REMOVED: usize = 50_000;

/// Runs until the drive is removed or its thread is told to stop.
pub fn follow(drive: &Drive, folder: &Path, pool: &ThreadPool, messages: &Receiver<Message>) {
    let file = folder.join(snapshot::file_name(&drive.root));
    if !drive.root.is_dir() {
        // It may have gone without a word after its last thread ended.
        drive.online.store(false, Ordering::Release);
        return;
    }
    let mut saved = load(drive, &file);
    drive.online.store(true, Ordering::Release);
    thread::scope(|scope| {
        let watcher = thread::Builder::new().name("index-watch".into());
        let watching = watcher.spawn_scoped(scope, || {
            // Without a watcher, the drive can still be searched. It is right again after the next scan.
            let _ = watch(&drive.root, &drive.stop, |heard| drive.send(Message::Heard(heard)));
            drive.send(Message::WatchEnded);
        });
        if watching.is_err() {
            drive.send(Message::WatchEnded);
        }
        let worker = Worker { drive, pool };
        // Says whether watching began. Later changes wait until the scan is done, and a hint
        // from outside that came earlier is answered by the scan itself.
        let first = messages.iter().find(|message| !matches!(message, Message::Heard(Heard::Changes(_))));
        if !matches!(first, Some(Message::Stop) | None) && worker.scan().is_ok() {
            save(drive, &file, &mut saved);
            if !matches!(first, Some(Message::WatchEnded)) {
                worker.follow_changes(messages);
                save(drive, &file, &mut saved);
            }
        }
        drive.stop.set();
    });
    if !drive.root.is_dir() {
        drive.online.store(false, Ordering::Release);
    }
}

/// Uses the saved names when there are none yet. Returns the state that is on the disk.
fn load(drive: &Drive, file: &Path) -> Option<u64> {
    if read(&drive.names).count() > 0 || !file.exists() {
        return None;
    }
    let job = Job::start(events::INDEX_LOAD);
    match snapshot::load(file) {
        Ok(names) => {
            let (count, changes) = (names.count(), names.changes);
            *write(&drive.names) = names;
            job.done(Some(count as u64));
            Some(changes)
        }
        Err(error) => {
            // The scan that follows builds everything again and replaces the file.
            job.failed(error.code());
            None
        }
    }
}

fn save(drive: &Drive, file: &Path, saved: &mut Option<u64>) {
    let names = read(&drive.names);
    if *saved != Some(names.changes) && snapshot::save(&names, file).is_ok() {
        // When saving fails, the older copy stays and the next start only has more to catch up.
        *saved = Some(names.changes);
    }
}

struct Worker<'a> {
    drive: &'a Drive,
    pool: &'a ThreadPool,
}

impl Worker<'_> {
    /// Reads the whole drive and corrects the index where it differs.
    fn scan(&self) -> Result<(), ListError> {
        let first = read(&self.drive.names).count() == 0;
        let job = Job::start(if first { events::INDEX_SCAN } else { events::INDEX_RESCAN });
        self.drive.skipped.store(0, Ordering::Relaxed);
        self.drive.scanning.store(true, Ordering::Release);
        let result = self.refresh(ROOT, self.drive.root.clone(), true);
        self.drive.scanning.store(false, Ordering::Release);
        match result {
            // Dropping the job logs that it was cancelled.
            Ok(()) if self.drive.is_stopping() => {}
            Ok(()) => job.done(Some(read(&self.drive.names).count() as u64)),
            Err(error) => job.failed(error.code()),
        }
        result
    }

    fn refresh(&self, id: u32, path: PathBuf, everything: bool) -> Result<(), ListError> {
        let (names, not_counted) = (&self.drive.names, AtomicUsize::new(0));
        // Later looks at a forbidden folder must not count it again.
        let skipped = if id == ROOT && everything { &self.drive.skipped } else { &not_counted };
        Refresh { names, pool: self.pool, skipped, stopped: &|| self.drive.is_stopping() }.folder(id, path, everything)
    }

    fn follow_changes(&self, messages: &Receiver<Message>) {
        while let Ok(first) = messages.recv() {
            let until = Instant::now() + COLLECT;
            let (mut overflow, mut changes) = (false, Vec::new());
            let mut next = Some(first);
            while let Some(message) = next {
                match message {
                    Message::Stop | Message::WatchEnded => return,
                    Message::Heard(Heard::Ready) => {}
                    Message::Heard(Heard::Overflow) => overflow = true,
                    Message::Heard(Heard::Changes(more)) => changes.extend(more),
                }
                next = messages.recv_timeout(until.saturating_duration_since(Instant::now())).ok();
            }
            if overflow {
                // Windows does not say which folder it was, so the whole drive is compared again.
                // A failure means the drive is going away, and the watcher reports that too.
                let _ = self.scan();
            } else {
                self.apply(changes);
            }
            self.pack();
        }
    }

    /// Looks at the folders where something changed. The disk decides, not the order of the reports,
    /// so the index ends up right however the changes were mixed.
    fn apply(&self, changes: Vec<Change>) {
        let mut folders = Folders::new();
        let mut old_name = None;
        for change in changes {
            match change {
                Change::Touched(path) => add_parent(&mut folders, &self.long(path)),
                Change::RenamedFrom(path) => {
                    add_parent(&mut folders, &path);
                    old_name = Some(path);
                }
                Change::Added(path) => {
                    let path = self.long(path);
                    add_parent(&mut folders, &path);
                    self.forget(&path);
                }
                Change::RenamedTo(path) => {
                    add_parent(&mut folders, &path);
                    match old_name.take() {
                        Some(old) if self.rename_folder(&old, &path) => {
                            move_below(&mut folders, &old, &path);
                            // An earlier refresh may already have seen a newer folder under the old name.
                            // Then the wrong names were moved, so the inside is compared as well.
                            folders.insert(path, true);
                        }
                        _ => self.forget(&path),
                    }
                }
            }
        }
        for (folder, everything) in folders {
            if self.drive.is_stopping() {
                return;
            }
            self.refresh_nearest(&folder, everything);
        }
    }

    /// Refreshes `folder`, or the closest folder above it that is in the index and on the disk.
    /// A closed folder is left alone: its parent tells whether it is still closed.
    fn refresh_nearest(&self, folder: &Path, everything: bool) {
        for path in folder.ancestors() {
            let names = read(&self.drive.names);
            let id = names.find(path).filter(|id| names.flags[*id as usize] & CLOSED == 0);
            drop(names);
            if let Some(id) = id
                && self.refresh(id, self.drive.root.join(path), everything && path == folder) != Err(ListError::Missing)
            {
                return;
            }
        }
    }

    /// Another folder may now have this name, so what we know about its inside is worth nothing.
    /// The refresh of its parent finds it again and reads it completely.
    fn forget(&self, path: &Path) {
        let names = read(&self.drive.names);
        let id = names.find(path).filter(|id| *id != ROOT && names.is_folder(*id));
        drop(names);
        if let Some(id) = id {
            let mut names = write(&self.drive.names);
            let parent = names.parents[id as usize];
            names.remove(parent, &[id]);
        }
    }

    /// Renames a known folder in place, which saves reading it again. False when it is not one.
    fn rename_folder(&self, old: &Path, new: &Path) -> bool {
        let names = read(&self.drive.names);
        let Some(id) = names.find(old).filter(|id| names.is_folder(*id) && old.parent() == new.parent()) else {
            return false;
        };
        let same = names.find(new) == Some(id);
        drop(names);
        if !same {
            self.forget(new);
        }
        if let Some(name) = new.file_name() {
            write(&self.drive.names).rename_folder(id, name);
        }
        true
    }

    /// Windows may report the old short form of a name. Only those contain `~`.
    fn long(&self, path: PathBuf) -> PathBuf {
        if !path.as_os_str().as_encoded_bytes().contains(&b'~') {
            return path;
        }
        // The item itself may be gone, but its folder usually is not.
        let full = self.drive.root.join(&path);
        let long = long_names(&full)
            .or_else(|| Some(long_names(full.parent()?)?.join(full.file_name()?)))
            .and_then(|long| Some(long.strip_prefix(&self.drive.root).ok()?.to_path_buf()));
        long.unwrap_or(path)
    }

    fn pack(&self) {
        let names = read(&self.drive.names);
        if names.removed > MANY_REMOVED + names.count() / 4 {
            // Copying needs no write lock, so searches go on meanwhile.
            let packed: Names = names.compact();
            drop(names);
            *write(&self.drive.names) = packed;
        }
    }
}

/// Folders to look at again, and for each whether to go into the folders it already has.
/// In order, so a folder comes before those inside it.
type Folders = BTreeMap<PathBuf, bool>;

fn add_parent(folders: &mut Folders, path: &Path) {
    if let Some(parent) = path.parent() {
        folders.entry(parent.into()).or_default();
    }
}

/// Changes seen inside a folder before it was renamed now belong to its new name.
/// The old names stay too: they cost little, and another folder may have the old name by now.
fn move_below(folders: &mut Folders, old: &Path, new: &Path) {
    let moved: Vec<(PathBuf, bool)> =
        folders.iter().filter_map(|(folder, everything)| Some((moved(folder, old, new)?, *everything))).collect();
    for (folder, everything) in moved {
        *folders.entry(folder).or_default() |= everything;
    }
}

/// `path` with `new` in place of `old`, or `None` when it is somewhere else.
/// Windows reports the capitals that a program used, so they are not compared.
fn moved(path: &Path, old: &Path, new: &Path) -> Option<PathBuf> {
    let small = |name: &OsStr| -> String { name.to_string_lossy().chars().map(small_letter).collect() };
    let mut names = path.iter();
    old.iter().all(|name| names.next().is_some_and(|other| small(other) == small(name))).then(|| {
        let mut moved = new.to_path_buf();
        moved.extend(names);
        moved
    })
}
