//! Instant search: every file name in one block of memory.
//!
//! Each drive has its own names and its own thread, which loads the saved copy, scans the drive and
//! then follows every change. Searches only read, so they never wait for the disk.

mod background;
mod drive;
mod live;
mod names;
mod news;
#[cfg(test)]
#[path = "../tests/unit/lib/speed.rs"]
mod speed;
#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard, atomic::Ordering, mpsc::channel,
    },
    thread::{self, JoinHandle},
    time::{Duration, SystemTime},
};

use backend_core::{
    logs::{Job, events},
    search::Words,
};
use backend_system::signal::Signal;

use crate::{background::Workers, drive::Drive, names::Names, names::snapshot};

pub use drive::list::ListError;
pub use live::search_folder;
pub use names::explore::{Explore, Explored, KindShare};
pub use names::journal::{Changed, Note, What};
pub use names::search::{Found, Results, Scope};
pub use names::totals::Total;
pub use news::News;

/// How one drive is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriveStatus {
    /// As it was given to [`Index::add_drive`].
    pub root: PathBuf,
    /// Its names can be found. False when the drive is not connected.
    pub online: bool,
    /// The whole drive is being read. Results may still be missing.
    pub scanning: bool,
    /// Changes are noticed by themselves. When false, call [`Index::add_drive`] to look again.
    pub followed: bool,
    /// Files and folders in the index.
    pub names: usize,
    /// Folders that Windows did not let us read.
    pub skipped: usize,
    /// Bytes of its names in memory.
    pub memory: usize,
    /// Bytes of its saved names on the disk.
    pub saved: u64,
    /// When the names were last known to be right.
    pub updated: Option<SystemTime>,
}

/// The names of all drives. Dropping it saves them and ends its threads.
pub struct Index {
    folder: PathBuf,
    workers: Arc<Workers>,
    // Drives are never taken out, so their place in the list can be used as a number.
    drives: RwLock<Vec<Arc<Drive>>>,
    threads: Mutex<Vec<Option<JoinHandle<()>>>>,
    /// Held while a drive is added or let go, which may take a while. `threads` never is.
    changing: Mutex<()>,
    previous: names::search::Previous,
    news: Arc<News>,
}

/// What came, went or got another name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// The newest first.
    pub list: Vec<Changed>,
    /// There are more than the ones here.
    pub has_more: bool,
    /// From here on every change is known. `None` when no drive was read to the end yet.
    pub since: Option<SystemTime>,
}

impl Index {
    /// An empty index that keeps its saved names in `folder`.
    pub fn new(folder: &Path) -> Self {
        Self::telling(folder, Arc::default())
    }

    /// Like [`Self::new`], and tells `news` whenever names, sizes or drives changed.
    pub fn telling(folder: &Path, news: Arc<News>) -> Self {
        Self {
            news,
            folder: folder.into(),
            workers: Arc::default(),
            drives: RwLock::default(),
            threads: Mutex::default(),
            changing: Mutex::default(),
            previous: names::search::Previous::default(),
        }
    }

    /// Adds a drive, or brings one back that was away. Returns at once: the work runs on its own thread.
    /// Does nothing when the drive is already followed.
    /// Fails when Windows gives no thread or signal.
    pub fn add_drive(&self, root: &Path) -> io::Result<()> {
        let _one = lock(&self.changing);
        let mut threads = self.threads();
        let mut drives = write(&self.drives);
        let known = drives.iter().position(|drive| drive.root == root);
        if known.is_some_and(|at| threads[at].as_ref().is_some_and(|thread| !thread.is_finished())) {
            return Ok(());
        }
        let (sender, messages) = channel();
        let stop = Signal::new()?;
        let old = known.map(|at| &drives[at]);
        let names = old.map_or_else(Names::new, |old| std::mem::replace(&mut *write(&old.names), Names::new()));
        let mut drive = Drive::new(root.into(), names, stop, sender);
        drive.news = self.news.clone();
        let drive = Arc::new(drive);
        if let Some(old) = old {
            drive.online.store(old.is_online(), Ordering::Release);
            drive.saved.store(old.saved.load(Ordering::Relaxed), Ordering::Relaxed);
        }
        let (worker, folder, workers) = (drive.clone(), self.folder.clone(), self.workers.clone());
        let thread = thread::Builder::new()
            .name("index-drive".into())
            .spawn(move || drive::follow::follow(&worker, &folder, &workers, &messages))?;
        match known {
            Some(at) => (drives[at], threads[at]) = (drive, Some(thread)),
            None => {
                drives.push(drive);
                threads.push(Some(thread));
            }
        }
        Ok(())
    }

    /// Hides a drive's results and lets go of it, so it can be ejected. Its names are saved.
    pub fn remove_drive(&self, root: &Path) {
        let _one = lock(&self.changing);
        let drives = read(&self.drives).clone();
        if let Some(at) = drives.iter().position(|drive| drive.root == root) {
            drives[at].online.store(false, Ordering::Release);
            drives[at].end();
            let thread = self.threads()[at].take();
            join(thread);
            drives[at].online.store(false, Ordering::Release);
            // Adding it again loads the saved copy.
            *write(&drives[at].names) = Names::new();
        }
    }

    /// Like [`Self::remove_drive`], and also deletes what was saved about it.
    pub fn leave_out(&self, root: &Path) {
        self.remove_drive(root);
        if let Some(drive) = read(&self.drives).iter().find(|drive| drive.root == root) {
            drive.saved.store(0, Ordering::Relaxed);
        }
        // Usually there is none. One that cannot be deleted now goes with `forget`.
        let _ = fs::remove_file(self.folder.join(snapshot::file_name(root)));
    }

    /// Saves the names and ends all threads. Waits for them.
    pub fn close(&self) {
        // All are told first, so they save at the same time.
        for drive in read(&self.drives).iter() {
            drive.end();
        }
        let threads: Vec<_> = self.threads().iter_mut().map(Option::take).collect();
        threads.into_iter().for_each(join);
    }

    /// The best `limit` results, best first, or `None` when `stopped` said so.
    /// Works while drives are still being read, with the names known so far.
    pub fn search(
        &self,
        words: &Words,
        scope: &Scope,
        limit: usize,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Option<Results> {
        let drives = read(&self.drives).clone();
        drives.iter().for_each(|drive| drive.want());
        names::search::search(&drives, &self.previous, words, scope, limit, stopped)
    }

    /// Whether something changed that [`Self::search`] cannot find yet. It will within two seconds of a search.
    pub fn is_behind(&self) -> bool {
        read(&self.drives).iter().any(|drive| drive.is_online() && drive.is_behind())
    }

    /// The first `limit` rows of a list about all drives, or `None` when `stopped` said so.
    pub fn explore(&self, view: Explore, limit: usize, stopped: &dyn Fn() -> bool) -> Option<Explored> {
        names::explore::explore(&read(&self.drives).clone(), view, limit, stopped)
    }

    /// What each folder directly inside `folder` holds in all. Empty when the index does not know `folder`.
    /// `None` when `stopped` said so. The names stay free for others between two folders.
    pub fn folder_sizes(&self, folder: &Path, stopped: &dyn Fn() -> bool) -> Option<Vec<(OsString, Total)>> {
        let Some((drive, below)) = self.drive_of(folder) else { return Some(Vec::new()) };
        let job = Job::start(events::INDEX_SIZES);
        let inside: Vec<OsString> = {
            let names = read(&drive.names);
            let folders = names.find(&below).into_iter().flat_map(|id| names.children(id));
            // What a link leads to is counted where it really is.
            folders.filter(|id| names.is_folder(*id) && !names.is_link(*id)).map(|id| names.block.exact(id)).collect()
        };
        let mut sizes = Vec::with_capacity(inside.len());
        for name in inside {
            if stopped() {
                return None;
            }
            let names = read(&drive.names);
            if let Some(id) = names.find(&below.join(&name)) {
                let total = names::totals::total(&names, id, false, stopped)?;
                drop(names);
                sizes.push((name, total));
            }
        }
        job.done(Some(sizes.len() as u64));
        Some(sizes)
    }

    /// The newest `limit` changes from `since` on, below `folder` or everywhere.
    pub fn changes(&self, since: SystemTime, limit: usize) -> Changes {
        let since = since.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_secs() as u32);
        let drives: Vec<_> = read(&self.drives).iter().filter(|drive| drive.is_known()).cloned().collect();
        let mut changes = Changes::default();
        let mut watched = 0;
        for drive in drives {
            let names = read(&drive.names);
            let (list, has_more) = names::journal::newest(&names, &drive.root, since, limit);
            changes.list.extend(list);
            changes.has_more |= has_more;
            // All drives together are known only from the time the last of them is.
            watched = watched.max(names.journal.since);
        }
        changes.list.sort_by_key(|changed| std::cmp::Reverse(changed.note.when));
        changes.has_more |= changes.list.len() > limit;
        changes.list.truncate(limit);
        changes.since = (watched != 0).then(|| SystemTime::UNIX_EPOCH + Duration::from_secs(watched.into()));
        changes
    }

    /// The drive that holds `folder`, when it was read completely once, and the way from its top folder.
    fn drive_of(&self, folder: &Path) -> Option<(Arc<Drive>, PathBuf)> {
        let drives = read(&self.drives);
        let known = drives.iter().filter(|drive| drive.is_known());
        // A folder tree inside another one is the closer answer.
        let own = known.filter_map(|drive| Some((drive.clone(), folder.strip_prefix(&drive.root).ok()?.to_path_buf())));
        own.max_by_key(|(drive, _)| drive.root.as_os_str().len())
    }

    /// Says that something at `path` turned out to be different, such as a result that no longer exists.
    pub fn check(&self, path: &Path) {
        for drive in read(&self.drives).iter() {
            if let Ok(below) = path.strip_prefix(&drive.root) {
                let change = drive::watch::Change::Touched(below.into());
                drive.hear(drive::watch::Heard::Changes(vec![change]));
            }
        }
    }

    /// How each drive is doing, in the order they were added. Never waits for the disk.
    pub fn status(&self) -> Vec<DriveStatus> {
        let threads = self.threads();
        let drives = read(&self.drives);
        let time = |seconds: u32| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds.into());
        let status = |(drive, thread): (&Arc<Drive>, &Option<JoinHandle<()>>)| DriveStatus {
            root: drive.root.clone(),
            online: drive.is_online(),
            scanning: drive.scanning.load(Ordering::Acquire),
            followed: thread.as_ref().is_some_and(|thread| !thread.is_finished()),
            names: drive.size().0,
            skipped: drive.skipped.load(Ordering::Relaxed),
            memory: drive.size().1,
            saved: drive.saved.load(Ordering::Relaxed),
            updated: Some(drive.updated.load(Ordering::Relaxed)).filter(|time| *time != 0).map(time),
        };
        drives.iter().zip(threads.iter()).map(status).collect()
    }

    fn threads(&self) -> MutexGuard<'_, Vec<Option<JoinHandle<()>>>> {
        lock(&self.threads)
    }
}

impl Drop for Index {
    fn drop(&mut self) {
        self.close();
    }
}

/// Deletes all saved names in `folder`. Only while no index uses it.
pub fn forget(folder: &Path) -> io::Result<()> {
    for (path, _) in saved_files(folder) {
        fs::remove_file(path)?;
    }
    // Only goes when it is empty, and an empty folder that stays does no harm.
    let _ = fs::remove_dir(folder);
    Ok(())
}

/// Bytes of all saved names in `folder`.
pub fn saved_size(folder: &Path) -> u64 {
    saved_files(folder).map(|(_, size)| size).sum()
}

/// Copies that were cut off while saving count too.
fn saved_files(folder: &Path) -> impl Iterator<Item = (PathBuf, u64)> {
    let ours = |path: &Path| path.extension().is_some_and(|ending| ending == "names" || ending == "new");
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let files = entries.filter_map(|entry| Some((entry.path(), entry.metadata().ok()?.len())));
    files.filter(move |(path, _)| ours(path))
}

fn join(thread: Option<JoinHandle<()>>) {
    if let Some(thread) = thread {
        // It only returns an error after a panic, and then there is nothing left to save.
        let _ = thread.join();
    }
}

fn lock<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A lock is still good after a panic elsewhere, so searches go on.
fn read<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(PoisonError::into_inner)
}

fn write<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(PoisonError::into_inner)
}
