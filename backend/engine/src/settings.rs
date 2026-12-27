//! The settings file, kept in memory and followed when it is edited by hand.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, SystemTime},
};

use backend_core::settings::{Settings, SettingsError, SettingsFile};

use crate::{Running, Shared};

/// How often we look at the file's date. It costs a few millionths of a second.
const CHECK: Duration = Duration::from_millis(500);

/// The user's settings. Small enough to read at start, before the first frame.
#[derive(Clone)]
pub struct SettingsStore {
    /// A copy that is never locked during disk work, so the window can read it at any time.
    current: Arc<Mutex<Settings>>,
    file: Arc<Mutex<SettingsFile>>,
    path: Arc<Path>,
    shared: Shared,
    /// How the file looked when we read it.
    opened: Option<(SystemTime, u64)>,
    problem: Option<&'static str>,
}

/// Something the user should see or be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsNews {
    /// Someone edited the file. The new settings are in use.
    Changed,
    /// The edit cannot be used, with a short reason. The settings stay as they were.
    NotUsed(&'static str),
    /// The database was damaged. It was kept as a copy and a new one was made.
    DatabaseReplaced,
}

impl SettingsStore {
    pub(crate) fn new(shared: &Shared) -> Self {
        let path = shared.data.join("settings.json");
        // Before reading, so that an edit in between is not missed.
        let opened = stamp(&path);
        let (file, problem) = SettingsFile::open(&path);
        Self {
            current: Arc::new(Mutex::new(file.settings().clone())),
            file: Arc::new(Mutex::new(file)),
            path: path.into(),
            shared: shared.clone(),
            opened,
            problem: problem.map(|problem| problem.code()),
        }
    }

    /// Reads a value from the current settings.
    pub fn read<T>(&self, read: impl FnOnce(&Settings) -> T) -> T {
        read(&lock(&self.current))
    }

    /// Changes and saves the settings. On an error the change still counts until the app closes.
    ///
    /// Waits for the disk. The window uses [`Self::change_later`].
    pub fn change(&self, change: impl FnOnce(&mut Settings)) -> Result<(), SettingsError> {
        let mut file = lock(&self.file);
        let result = file.change(change);
        lock(&self.current).clone_from(file.settings());
        result
    }

    /// Like [`Self::change`], on a thread of its own. Sends a short reason when it could not be saved.
    ///
    /// Dropping the job does not stop it, so no change is lost.
    pub fn change_later(
        &self,
        change: impl FnOnce(&mut Settings) + Send + 'static,
    ) -> io::Result<Running<&'static str>> {
        let store = self.clone();
        Running::start("save settings", move |events, _| {
            if let Err(error) = store.change(change) {
                events.send(error.code());
            }
        })
    }

    /// Reads the file again after someone edited it. True when something changed.
    pub fn reload(&self) -> Result<bool, SettingsError> {
        let mut file = lock(&self.file);
        let changed = file.reload();
        lock(&self.current).clone_from(file.settings());
        changed
    }

    /// Follows edits by hand, until the job is dropped.
    pub fn watch(&self) -> io::Result<Running<SettingsNews>> {
        let store = self.clone();
        Running::start("settings", move |events, cancel| {
            let (mut last, mut is_new) = (store.opened, false);
            while !cancel.is_stopped() {
                if store.shared.take_damaged_copy().is_some() {
                    events.send(SettingsNews::DatabaseReplaced);
                }
                let now = stamp(&store.path);
                // An editor writes in steps, so the file must rest for one round.
                if now != last {
                    (last, is_new) = (now, true);
                } else if std::mem::take(&mut is_new) {
                    match store.reload() {
                        Ok(false) => {}
                        Ok(true) => _ = events.send(SettingsNews::Changed),
                        Err(error) => _ = events.send(SettingsNews::NotUsed(error.code())),
                    }
                }
                thread::sleep(CHECK);
            }
        })
    }

    /// The file to edit by hand, made first when there is none. Sends its path, or a short reason.
    pub fn file_to_edit(&self) -> io::Result<Running<Result<PathBuf, &'static str>>> {
        let store = self.clone();
        Running::start("settings file", move |events, _| {
            let made = if store.path.exists() { Ok(()) } else { store.change(|_| {}) };
            events.send(made.map(|()| store.path.to_path_buf()).map_err(|error| error.code()));
        })
    }

    /// Why the file could not be used at start, to tell the user.
    pub fn problem(&self) -> Option<&'static str> {
        self.problem
    }
}

/// Changes whenever the file does. `None` when there is no file.
fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let data = fs::metadata(path).ok()?;
    Some((data.modified().ok()?, data.len()))
}

/// A panic in another worker leaves whole settings behind, so carry on.
fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
#[path = "../tests/unit/settings.rs"]
mod tests;
