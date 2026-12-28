//! Turns the index on and off, and says how it is doing.
//!
//! Turned off, nothing of it is left:
//! no thread, no names in memory, nothing that follows a drive.

use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::SystemTime,
};

use backend_core::logs::{Job, events};
use backend_index::News;

use crate::session::{FindDrives, Session, find_drives, is_reading};

/// How the index is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexInfo {
    pub state: IndexState,
    /// Files and folders that can be found.
    pub names: u64,
    /// Bytes in memory.
    pub memory: u64,
    /// Bytes on the disk. With the index off, what it left there.
    pub disk: u64,
    /// By letter. Empty while the index is off.
    pub drives: Vec<IndexDrive>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexState {
    Off,
    /// It is on, and has not looked at the drives yet.
    Starting,
    /// A drive is being read. What is known already can be found.
    Reading,
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexDrive {
    /// Such as `C:\`.
    pub root: PathBuf,
    pub names: u64,
    pub reading: bool,
    /// The user left it out.
    pub skipped: bool,
    /// When its names were last known to be right.
    pub updated: Option<SystemTime>,
}

/// The switch of the index.
pub struct Indexing {
    /// Where the names are saved.
    folder: Arc<Path>,
    now: Mutex<Now>,
    find: FindDrives,
    /// Bytes in `folder` while the index is off.
    left: Arc<AtomicU64>,
    /// Told of every change, also when the index is turned off and on again.
    pub news: Arc<News>,
}

#[derive(Default)]
struct Now {
    session: Option<Arc<Session>>,
    /// The thread that started or ended last. The next one waits for it, so two never use the folder at once.
    last: Option<JoinHandle<()>>,
}

impl Indexing {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.into(),
            now: Mutex::default(),
            find: Arc::new(find_drives),
            left: Arc::default(),
            news: Arc::default(),
        }
    }

    /// The running index, or `None` when it is off.
    pub fn session(&self) -> Option<Arc<Session>> {
        lock(&self.now).session.clone()
    }

    /// Turns the index on or off, or changes which drives it leaves out. Returns at once.
    pub fn follow(&self, on: bool, skips: Vec<String>) {
        let mut now = lock(&self.now);
        match (&now.session, on) {
            (Some(session), true) => {
                let mut choice = lock(&session.choice);
                if choice.skips != skips {
                    choice.skips = skips;
                    drop(choice);
                    session.ask_drives();
                }
            }
            (Some(_), false) => now.end(),
            (None, true) => self.begin(&mut now, skips, false),
            (None, false) => {}
        }
    }

    /// Reads every drive anew. An error when the index is off.
    pub fn rebuild(&self) -> io::Result<()> {
        let mut now = lock(&self.now);
        let Some(session) = &now.session else { return Err(io::Error::other("index_is_off")) };
        let skips = lock(&session.choice).skips.clone();
        now.end();
        self.begin(&mut now, skips, true);
        Ok(())
    }

    /// Deletes what was saved. An error while the index is on.
    pub fn forget(&self) -> io::Result<()> {
        let mut now = lock(&self.now);
        if now.session.is_some() {
            return Err(io::Error::other("index_is_on"));
        }
        self.tidy(&mut now, true)
    }

    /// Finds out how much is on the disk. Only while the index is off, and only a wrong number when it fails.
    pub fn measure(&self) {
        let _ = self.tidy(&mut lock(&self.now), false);
    }

    /// Turns the index off and waits until everything is saved.
    pub fn close(&self) {
        let last = {
            let mut now = lock(&self.now);
            now.end();
            now.last.take()
        };
        join(last);
    }

    /// Only from memory, so the window may call it at any time.
    pub fn info(&self) -> IndexInfo {
        let Some(session) = self.session() else {
            let disk = self.left.load(Ordering::Relaxed);
            return IndexInfo { state: IndexState::Off, names: 0, memory: 0, disk, drives: Vec::new() };
        };
        let status = session.index.status();
        // One that is away has no names in memory, and nobody can search it.
        let here = status.iter().filter(|drive| drive.online || drive.followed);
        let mut drives: Vec<IndexDrive> = here
            .map(|drive| IndexDrive {
                root: drive.root.clone(),
                names: drive.names as u64,
                reading: is_reading(drive),
                skipped: false,
                updated: drive.updated,
            })
            .collect();
        let skipped = lock(&session.choice).left_out.clone();
        drives.extend(skipped.into_iter().map(|root| IndexDrive {
            root,
            names: 0,
            reading: false,
            skipped: true,
            updated: None,
        }));
        drives.sort_by(|a, b| a.root.cmp(&b.root));
        let state = if session.is_starting(&status) {
            IndexState::Starting
        } else if status.iter().any(is_reading) {
            IndexState::Reading
        } else {
            IndexState::Ready
        };
        IndexInfo {
            state,
            names: drives.iter().map(|drive| drive.names).sum(),
            memory: status.iter().map(|drive| drive.memory as u64).sum(),
            disk: status.iter().map(|drive| drive.saved).sum(),
            drives,
        }
    }

    #[cfg(test)]
    pub fn use_for_test(&self, session: Session) -> Arc<Session> {
        lock(&self.now).session.insert(Arc::new(session)).clone()
    }

    fn begin(&self, now: &mut Now, skips: Vec<String>, anew: bool) {
        let begun = Session::new(&self.folder, skips, self.find.clone(), self.news.clone()).and_then(|session| {
            let session = Arc::new(session);
            let (worker, folder, left, before) =
                (session.clone(), self.folder.clone(), self.left.clone(), now.last.take());
            let run = move || {
                join(before);
                if anew {
                    // What cannot be deleted is written over.
                    let _ = backend_index::forget(&folder);
                }
                worker.run(anew);
                left.store(backend_index::saved_size(&folder), Ordering::Relaxed);
            };
            now.last = Some(thread::Builder::new().name("index".into()).spawn(run)?);
            Ok(session)
        });
        match begun {
            Ok(session) => now.session = Some(session),
            // Folders are searched live then.
            Err(_) => Job::start(events::INDEX_LOAD).failed("no_thread"),
        }
    }

    fn tidy(&self, now: &mut Now, forget: bool) -> io::Result<()> {
        let (folder, left, before) = (self.folder.clone(), self.left.clone(), now.last.take());
        let work = move || {
            join(before);
            if forget {
                // What is left shows in the size, and the user can try again.
                let _ = backend_index::forget(&folder);
            }
            left.store(backend_index::saved_size(&folder), Ordering::Relaxed);
        };
        now.last = Some(thread::Builder::new().name("index".into()).spawn(work)?);
        Ok(())
    }
}

impl Now {
    /// The session's own thread saves and frees everything, so nobody waits here.
    fn end(&mut self) {
        if let Some(session) = self.session.take() {
            let stop = session.stop.clone();
            // First, so that this is never the last one, which would have to free the names.
            drop(session);
            stop.set();
        }
    }
}

pub fn join(thread: Option<JoinHandle<()>>) {
    if let Some(thread) = thread {
        // It only returns an error after a panic, and then there is nothing left to wait for.
        let _ = thread.join();
    }
}

/// A lock is still good after a panic elsewhere.
pub fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
#[path = "../tests/unit/index.rs"]
mod tests;
