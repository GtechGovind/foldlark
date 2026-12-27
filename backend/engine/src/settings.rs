//! The settings file, kept in memory and followed when it is edited by hand.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant, SystemTime},
};

use backend_core::{
    logs::{Job, events::SETTINGS_SAVE},
    settings::{Settings, SettingsError, SettingsFile},
};
use backend_system::folders::{Notice, Woken};
use serde_json::Value;

use crate::{Running, Shared};

#[path = "settings_carry.rs"]
mod carry;

pub use carry::Exchanged;
use carry::Others;

/// An editor writes in steps, so the file must stay the same this long before it is read.
const REST: Duration = Duration::from_millis(400);

/// The user's settings. Small enough to read at start, before the first frame.
#[derive(Clone)]
pub struct SettingsStore {
    /// Never locked during disk work, so the window can read and change it at any time.
    current: Arc<Mutex<Current>>,
    file: Arc<Mutex<SettingsFile>>,
    path: Arc<Path>,
    /// Held while settings go to the shared folder and come from it.
    exchanging: Arc<Mutex<()>>,
    shared: Shared,
    /// How the file looked when we read it.
    opened: Option<(SystemTime, u64)>,
    problem: Option<&'static str>,
}

/// Every field in which the two differ still has to be written.
struct Current {
    in_use: Settings,
    /// As the file has it.
    in_file: Settings,
}

/// Something the user should see or be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsNews {
    /// Someone edited the file. The new settings are in use.
    Changed,
    /// The edit cannot be used, with a short reason. The settings stay as they were.
    NotUsed(&'static str),
    /// Another PC changed settings at the same time. The version that lost is a copy in the shared folder.
    KeptCopy,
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
            current: Arc::new(Mutex::new(Current {
                in_use: file.settings().clone(),
                in_file: file.settings().clone(),
            })),
            file: Arc::new(Mutex::new(file)),
            path: path.into(),
            exchanging: Arc::default(),
            shared: shared.clone(),
            opened,
            problem: problem.map(|problem| problem.code()),
        }
    }

    /// Reads a value from the current settings.
    pub fn read<T>(&self, read: impl FnOnce(&Settings) -> T) -> T {
        read(&lock(&self.current).in_use)
    }

    /// Changes and saves the settings. On an error the change still counts until the app closes.
    ///
    /// Waits for the disk. The window uses [`Self::change_later`].
    pub fn change(&self, change: impl FnOnce(&mut Settings)) -> Result<(), SettingsError> {
        self.change_here(change)?;
        self.give_to_others();
        Ok(())
    }

    /// Writes what was only tried out so far, without waiting for a shared folder. For the end of the app.
    pub fn save_now(&self) -> Result<(), SettingsError> {
        self.change_here(|_| {})
    }

    /// Only on this PC.
    fn change_here(&self, change: impl FnOnce(&mut Settings)) -> Result<(), SettingsError> {
        self.try_out(change);
        self.save(&mut lock(&self.file))
    }

    /// A shared folder that cannot be reached now gets the change with the next one, or at the next start.
    fn give_to_others(&self) {
        let _ = self.exchange();
    }

    /// Changes the settings in memory only, such as while a slider is dragged.
    /// The next [`Self::change`] or [`Self::change_later`] saves this too.
    pub fn try_out(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut lock(&self.current).in_use);
    }

    /// Like [`Self::change`], but only the change itself is made now. The disk is left to another thread.
    /// Sends a short reason when it could not be saved.
    ///
    /// Many changes in a row are saved together, and always with the newest values.
    /// Dropping the job does not stop it, so no change is lost.
    pub fn change_later(&self, change: impl FnOnce(&mut Settings)) -> io::Result<Running<&'static str>> {
        self.try_out(change);
        let store = self.clone();
        Running::start("save settings", move |events, _| {
            let mut file = lock(&store.file);
            // The one before may have saved this change with its own.
            let is_saved = {
                let current = lock(&store.current);
                current.in_use == current.in_file
            };
            if !is_saved {
                if let Err(error) = store.save(&mut file) {
                    events.send(error.code());
                }
                drop(file);
                store.give_to_others();
            }
        })
    }

    /// Writes what is in use when the caller has got hold of `file`, so an older value never comes last.
    fn save(&self, file: &mut SettingsFile) -> Result<(), SettingsError> {
        let (in_use, in_file) = {
            let current = lock(&self.current);
            (current.in_use.clone(), current.in_file.clone())
        };
        let job = Job::start(SETTINGS_SAVE);
        let result = file.change(|settings| *settings = with_changes(settings, &in_file, &in_use));
        self.take_over(file, &in_use);
        match result {
            Ok(()) => job.done(None),
            Err(error) => job.failed(error.code()),
        }
        result
    }

    /// Uses what `file` holds now, and keeps every change that was made after `before`.
    fn take_over(&self, file: &SettingsFile, before: &Settings) {
        let mut current = lock(&self.current);
        current.in_use = with_changes(file.settings(), before, &current.in_use);
        current.in_file.clone_from(file.settings());
    }

    /// Reads the file again after someone edited it. True when something changed.
    pub fn reload(&self) -> Result<bool, SettingsError> {
        let mut file = lock(&self.file);
        let changed = file.reload();
        let before = lock(&self.current).in_file.clone();
        self.take_over(&file, &before);
        changed
    }

    /// Follows edits by hand, until the job is dropped. Sleeps while nothing in the app's folder changes.
    pub fn watch(&self) -> io::Result<Running<SettingsNews>> {
        let store = self.clone();
        Running::start("settings", move |events, cancel| {
            // Without these the edits count at the next start.
            let _ = fs::create_dir_all(&store.shared.data);
            let (Ok(stop), Ok(notice)) = (cancel.signal(), Notice::of_files(&store.shared.data)) else { return };
            let mut last = store.opened;
            let mut edited: Option<Instant> = None;
            let mut others = Others::default();
            loop {
                // The copy of a damaged database is made in the same folder, so that wakes us too.
                if store.shared.take_damaged_copy().is_some() {
                    events.send(SettingsNews::DatabaseReplaced);
                }
                let done = others.follow(&store);
                if done.changed {
                    events.send(SettingsNews::Changed);
                }
                if done.kept_copy {
                    events.send(SettingsNews::KeptCopy);
                }
                let now = stamp(&store.path);
                if now != last {
                    (last, edited) = (now, Some(Instant::now()));
                } else if edited.is_some_and(|at| at.elapsed() >= REST) {
                    edited = None;
                    match store.reload() {
                        Ok(false) => {}
                        Ok(true) => {
                            events.send(SettingsNews::Changed);
                            store.give_to_others();
                        }
                        Err(error) => _ = events.send(SettingsNews::NotUsed(error.code())),
                    }
                }
                let rest = edited.map(|at| REST.saturating_sub(at.elapsed()));
                let rest = rest.into_iter().chain(others.rest()).min();
                match notice.wait_with(others.notice(), &stop, rest) {
                    (Woken::Stopped, _) => return,
                    (Woken::Changed, true) => others.heard(),
                    _ => {}
                }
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

/// `base` with every field that differs between `old` and `new` as `new` has it.
fn with_changes(base: &Settings, old: &Settings, new: &Settings) -> Settings {
    if old == new {
        return base.clone();
    }
    let fields = |settings| match serde_json::to_value(settings) {
        Ok(Value::Object(fields)) => fields,
        _ => Default::default(),
    };
    let (mut merged, old, new_fields) = (fields(base), fields(old), fields(new));
    merged.retain(|name, _| new_fields.contains_key(name) || !old.contains_key(name));
    for (name, value) in new_fields {
        if old.get(&name) != Some(&value) {
            merged.insert(name, value);
        }
    }
    serde_json::from_value(Value::Object(merged)).unwrap_or_else(|_| new.clone())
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
