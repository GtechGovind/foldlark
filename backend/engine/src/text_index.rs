//! Turns the index of text on and off, and says how it is doing. The plugin `text-index` builds it.
//!
//! Turned off, no thread is left and no folder is followed. What was saved stays until it is deleted.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use backend_core::{
    logs::{Job, events},
    search::{Touched, WaitsFor, is_within},
};
use plugin_api::Plugin;

use crate::{
    index::{join, lock},
    text_session::TextSession,
};

/// A search may still have the file open when it is to be deleted. It is tried this often.
const TRIES: u32 = 50;
const TRY_AGAIN: Duration = Duration::from_millis(100);

/// How the index of text is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextIndexInfo {
    pub state: TextIndexState,
    /// Files whose text can be found. Zero until it was looked at once.
    pub files: u64,
    /// Bytes on the disk, also those that are left while it is off.
    pub disk: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextIndexState {
    /// Turned off, or no folder was chosen.
    Off,
    /// It begins in a moment.
    Starting,
    /// Files are being read.
    Reading,
    /// It goes on when the PC is plugged in or has less to do.
    Waiting(WaitsFor),
    Ready,
    /// The program for it is missing or fails. Files are searched directly.
    Unavailable,
}

/// The switch of the index of text.
pub struct TextIndex {
    plugin: Arc<Plugin>,
    /// The app's own folder, which is never read for the index.
    data: Arc<Path>,
    now: Mutex<Now>,
    disk: Arc<AtomicU64>,
}

#[derive(Default)]
struct Now {
    /// What was asked for last: whether it is on, and for which folders.
    asked: Option<(bool, Vec<PathBuf>)>,
    session: Option<Arc<TextSession>>,
    /// The thread that started or ended last. The next one waits for it, so two never use the file at once.
    last: Option<JoinHandle<()>>,
}

impl TextIndex {
    pub fn new(plugin: Arc<Plugin>, data: Arc<Path>) -> Self {
        Self { plugin, data, now: Mutex::default(), disk: Arc::default() }
    }

    /// Turns it on for `folders`, or off. Returns at once.
    pub fn follow(&self, on: bool, folders: &[String]) {
        let mut now = lock(&self.now);
        let folders = if on { usable(folders) } else { Vec::new() };
        let asked = Some((on, folders.clone()));
        if now.asked == asked {
            return;
        }
        now.asked = asked;
        now.end();
        if folders.is_empty() {
            // When the last folder was taken away, nothing of it may stay.
            self.tidy(&mut now, on);
        } else {
            self.begin(&mut now, folders);
        }
    }

    /// Deletes everything that was saved. An error while it is on.
    pub fn forget(&self) -> io::Result<()> {
        let mut now = lock(&self.now);
        if now.session.is_some() {
            return Err(io::Error::other("index_is_on"));
        }
        self.tidy(&mut now, true);
        Ok(())
    }

    /// Turns it off and waits until its threads have ended.
    pub fn close(&self) {
        let last = {
            let mut now = lock(&self.now);
            now.end();
            now.last.take()
        };
        join(last);
    }

    /// Only from memory, so the window may call it at any time.
    pub fn info(&self) -> TextIndexInfo {
        let session = lock(&self.now).session.clone();
        let (state, files) = session.map_or((TextIndexState::Off, 0), |session| session.state());
        TextIndexInfo { state, files, disk: self.disk.load(Relaxed) }
    }

    /// The folders that are completely in the index, and what changed in them since.
    pub fn known(&self) -> (Vec<PathBuf>, Vec<Touched>) {
        let session = lock(&self.now).session.clone();
        session.map(|session| session.known()).unwrap_or_default()
    }

    fn begin(&self, now: &mut Now, folders: Vec<PathBuf>) {
        let begun = TextSession::new(folders, self.data.clone()).and_then(|session| {
            let session = Arc::new(session);
            let (worker, plugin, before) = (session.clone(), self.plugin.clone(), now.last.take());
            let (folder, disk) = (folder(&self.data), self.disk.clone());
            let run = move || {
                join(before);
                worker.run(&plugin, &|| disk.store(size(&folder), Relaxed));
            };
            now.last = Some(thread::Builder::new().name("text-index".into()).spawn(run)?);
            Ok(session)
        });
        match begun {
            Ok(session) => now.session = Some(session),
            // Files are searched directly then.
            Err(_) => Job::start(events::TEXT_INDEX_BUILD).failed("no_thread"),
        }
    }

    fn tidy(&self, now: &mut Now, forget: bool) {
        let (folder, disk, before) = (folder(&self.data), self.disk.clone(), now.last.take());
        let work = move || {
            join(before);
            for _ in 0..TRIES {
                if !forget || !folder.exists() || fs::remove_dir_all(&folder).is_ok() {
                    break;
                }
                thread::sleep(TRY_AGAIN);
            }
            // What could not be deleted shows here, and the user can try again.
            disk.store(size(&folder), Relaxed);
        };
        match thread::Builder::new().name("text-index".into()).spawn(work) {
            Ok(thread) => now.last = Some(thread),
            Err(_) => Job::start(events::TEXT_INDEX_BUILD).failed("no_thread"),
        }
    }
}

impl Now {
    /// The session's own thread ends everything, so nobody waits here.
    fn end(&mut self) {
        if let Some(session) = self.session.take() {
            session.end();
        }
    }
}

/// Where the plugin keeps the index.
fn folder(data: &Path) -> PathBuf {
    data.join("text-index")
}

fn size(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.filter_map(|entry| Some(entry.metadata().ok()?.len())).sum()
}

/// Whole paths, each once, and none that is inside another one.
fn usable(folders: &[String]) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = folders.iter().map(PathBuf::from).filter(|folder| folder.is_absolute()).collect();
    all.sort_by_key(|folder| folder.components().count());
    let mut usable: Vec<PathBuf> = Vec::new();
    for folder in all {
        if !usable.iter().any(|other| is_within(&folder, other)) {
            usable.push(folder);
        }
    }
    usable
}

#[cfg(test)]
#[path = "../tests/unit/text_index.rs"]
mod tests;
