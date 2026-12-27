//! The settings file, kept in memory and followed when it is edited by hand.

use std::sync::{Arc, Mutex, PoisonError};

use backend_core::settings::{Settings, SettingsError, SettingsFile};

use crate::Shared;

/// The user's settings. Small enough to read at start, before the first frame.
#[derive(Clone)]
pub struct SettingsStore {
    file: Arc<Mutex<SettingsFile>>,
    problem: Option<&'static str>,
}

impl SettingsStore {
    pub(crate) fn new(shared: &Shared) -> Self {
        let (file, problem) = SettingsFile::open(&shared.data.join("settings.json"));
        Self { file: Arc::new(Mutex::new(file)), problem: problem.map(|problem| problem.code()) }
    }

    /// Reads a value from the current settings.
    pub fn read<T>(&self, read: impl FnOnce(&Settings) -> T) -> T {
        read(self.file.lock().unwrap_or_else(PoisonError::into_inner).settings())
    }

    /// Changes and saves the settings. On an error the change still counts until the app closes.
    pub fn change(&self, change: impl FnOnce(&mut Settings)) -> Result<(), SettingsError> {
        self.file.lock().unwrap_or_else(PoisonError::into_inner).change(change)
    }

    /// Reads the file again after someone edited it. True when something changed.
    pub fn reload(&self) -> Result<bool, SettingsError> {
        self.file.lock().unwrap_or_else(PoisonError::into_inner).reload()
    }

    /// Why the file could not be used at start, to tell the user.
    pub fn problem(&self) -> Option<&'static str> {
        self.problem
    }
}
