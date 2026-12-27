//! Instant search: every file name in one block of memory.
//!
//! Each drive has its own names and its own thread, which loads the saved copy, scans the drive and
//! then follows every change. Searches only read, so they never wait for the disk.

mod drive;
mod follow;
mod list;
mod live;
mod name_block;
mod names;
mod refresh;
mod search;
mod snapshot;
#[cfg(test)]
mod speed;
#[cfg(test)]
mod tests;
mod watch;

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::channel,
    },
    thread::{self, JoinHandle},
};

use backend_core::search::Words;
use rayon::{ThreadPool, ThreadPoolBuilder};

use crate::{drive::Drive, names::Names, watch::Signal};

pub use list::ListError;
pub use live::search_folder;
pub use search::{Found, Results, Scope};

/// Why the index could not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexError {
    /// The folder for the saved names cannot be used.
    NoFolder,
    /// Windows gave no thread or signal.
    NoThread,
}

impl IndexError {
    /// A short fixed reason for the log.
    pub fn code(self) -> &'static str {
        match self {
            Self::NoFolder => "no_folder",
            Self::NoThread => "no_thread",
        }
    }
}

impl From<io::Error> for IndexError {
    fn from(_: io::Error) -> Self {
        Self::NoThread
    }
}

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
}

/// The names of all drives. Dropping it saves them and ends its threads.
pub struct Index {
    folder: PathBuf,
    pool: Arc<ThreadPool>,
    // Drives are never taken out, so their place in the list can be used as a number.
    drives: RwLock<Vec<Arc<Drive>>>,
    threads: Mutex<Vec<Option<JoinHandle<()>>>>,
    previous: search::Previous,
}

impl Index {
    /// An empty index that keeps its saved names in `folder`.
    pub fn new(folder: &Path) -> Result<Self, IndexError> {
        fs::create_dir_all(folder).map_err(|_| IndexError::NoFolder)?;
        // Half of the processors stay free for the user.
        let half = thread::available_parallelism().map_or(1, |all| (all.get() / 2).max(1));
        let pool = ThreadPoolBuilder::new().num_threads(half).thread_name(|_| "index-scan".into()).build();
        Ok(Self {
            folder: folder.into(),
            pool: Arc::new(pool.map_err(|_| IndexError::NoThread)?),
            drives: RwLock::default(),
            threads: Mutex::default(),
            previous: search::Previous::default(),
        })
    }

    /// Adds a drive, or brings one back that was away. Returns at once: the work runs on its own thread.
    /// Does nothing when the drive is already followed.
    pub fn add_drive(&self, root: &Path) -> Result<(), IndexError> {
        let mut threads = self.threads();
        let mut drives = write(&self.drives);
        let known = drives.iter().position(|drive| drive.root == root);
        if known.is_some_and(|at| threads[at].as_ref().is_some_and(|thread| !thread.is_finished())) {
            return Ok(());
        }
        let (sender, messages) = channel();
        let old = known.map(|at| &drives[at]);
        let drive = Arc::new(Drive {
            root: root.into(),
            stop: Signal::new()?,
            online: AtomicBool::new(old.is_some_and(|old| old.is_online())),
            names: RwLock::new(
                old.map_or_else(Names::new, |old| std::mem::replace(&mut *write(&old.names), Names::new())),
            ),
            scanning: AtomicBool::new(false),
            skipped: AtomicUsize::new(0),
            stopping: AtomicBool::new(false),
            messages: Mutex::new(sender),
        });
        let (worker, folder, pool) = (drive.clone(), self.folder.clone(), self.pool.clone());
        let thread = thread::Builder::new()
            .name("index-drive".into())
            .spawn(move || follow::follow(&worker, &folder, &pool, &messages))?;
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
        let mut threads = self.threads();
        let drives = read(&self.drives).clone();
        if let Some(at) = drives.iter().position(|drive| drive.root == root) {
            drives[at].online.store(false, Ordering::Release);
            drives[at].end();
            join(threads[at].take());
            drives[at].online.store(false, Ordering::Release);
        }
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
        search::search(&drives, &self.previous, words, scope, limit, stopped)
    }

    /// Says that something at `path` turned out to be different, such as a result that no longer exists.
    pub fn check(&self, path: &Path) {
        for drive in read(&self.drives).iter() {
            if let Ok(below) = path.strip_prefix(&drive.root) {
                let change = watch::Change::Touched(below.into());
                drive.send(drive::Message::Heard(watch::Heard::Changes(vec![change])));
            }
        }
    }

    /// How each drive is doing, in the order they were added.
    pub fn status(&self) -> Vec<DriveStatus> {
        let threads = self.threads();
        let drives = read(&self.drives);
        let status = |(drive, thread): (&Arc<Drive>, &Option<JoinHandle<()>>)| DriveStatus {
            root: drive.root.clone(),
            online: drive.is_online(),
            scanning: drive.scanning.load(Ordering::Acquire),
            followed: thread.as_ref().is_some_and(|thread| !thread.is_finished()),
            names: read(&drive.names).count(),
            skipped: drive.skipped.load(Ordering::Relaxed),
        };
        drives.iter().zip(threads.iter()).map(status).collect()
    }

    fn threads(&self) -> MutexGuard<'_, Vec<Option<JoinHandle<()>>>> {
        self.threads.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Index {
    fn drop(&mut self) {
        // All are told first, so they save at the same time.
        for drive in read(&self.drives).iter() {
            drive.end();
        }
        for thread in self.threads().iter_mut() {
            join(thread.take());
        }
    }
}

fn join(thread: Option<JoinHandle<()>>) {
    if let Some(thread) = thread {
        // It only returns an error after a panic, and then there is nothing left to save.
        let _ = thread.join();
    }
}

/// A lock is still good after a panic elsewhere, so searches go on.
fn read<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(PoisonError::into_inner)
}

fn write<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(PoisonError::into_inner)
}
