//! The cheapest way to hear that something in a folder changed, without hearing what.

use super::{FolderError, long_path};
use crate::signal::{Signal, wait_any};
use std::{path::Path, time::Duration};
use windows::{
    Win32::{Foundation::HANDLE, Storage::FileSystem::*},
    core::HSTRING,
};

const FILES: FILE_NOTIFY_CHANGE =
    FILE_NOTIFY_CHANGE(FILE_NOTIFY_CHANGE_FILE_NAME.0 | FILE_NOTIFY_CHANGE_SIZE.0 | FILE_NOTIFY_CHANGE_LAST_WRITE.0);

/// Hears when something in a folder changes.
pub struct Notice(HANDLE);

/// Why [`Notice::wait`] came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Woken {
    Stopped,
    Changed,
    /// Nothing happened within the limit.
    Quiet,
}

impl Notice {
    /// Hears when files come, go or are written.
    pub fn of_files(folder: &Path) -> Result<Self, FolderError> {
        Self::open(folder, false, FILES)
    }

    /// The same for everything below the folder too, and also for folders.
    pub fn of_everything(folder: &Path) -> Result<Self, FolderError> {
        Self::open(folder, true, FILES | FILE_NOTIFY_CHANGE_DIR_NAME)
    }

    /// Hears when folders come, go or get another name.
    pub fn of_folders(folder: &Path) -> Result<Self, FolderError> {
        Self::open(folder, false, FILE_NOTIFY_CHANGE_DIR_NAME)
    }

    fn open(folder: &Path, is_deep: bool, what: FILE_NOTIFY_CHANGE) -> Result<Self, FolderError> {
        let folder = HSTRING::from(long_path(folder)?.as_path());
        // SAFETY: the text lives until the call returns, and `drop` closes the handle.
        Ok(Self(unsafe { FindFirstChangeNotificationW(&folder, is_deep, what)? }))
    }

    /// Sleeps until something changes, `stop` is set or `limit` has passed.
    pub fn wait(&self, stop: &Signal, limit: Option<Duration>) -> Woken {
        Self::wait_for(&[self], stop, limit)
    }

    /// The same for several folders at once.
    pub fn wait_for(notices: &[&Self], stop: &Signal, limit: Option<Duration>) -> Woken {
        let handles: Vec<_> = [stop.handle()].into_iter().chain(notices.iter().map(|notice| notice.0)).collect();
        match wait_any(&handles, limit) {
            Some(0) => Woken::Stopped,
            Some(place) => {
                notices[place - 1].listen_again();
                Woken::Changed
            }
            None => Woken::Quiet,
        }
    }

    /// Like [`Self::wait`], and also hears `other`. True when the change was there.
    pub fn wait_with(&self, other: Option<&Self>, stop: &Signal, limit: Option<Duration>) -> (Woken, bool) {
        let Some(other) = other else { return (self.wait(stop, limit), false) };
        match wait_any(&[stop.handle(), self.0, other.0], limit) {
            Some(0) => (Woken::Stopped, false),
            Some(at) => {
                let is_other = at == 2;
                if is_other { other } else { self }.listen_again();
                (Woken::Changed, is_other)
            }
            None => (Woken::Quiet, false),
        }
    }

    pub(super) fn handle(&self) -> HANDLE {
        self.0
    }

    /// Must follow every change that was heard, or the handle stays set.
    pub(super) fn listen_again(&self) {
        // SAFETY: the handle is open. This fails only when the drive has gone, and then nothing can change.
        let _ = unsafe { FindNextChangeNotification(self.0) };
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        // SAFETY: the handle is open and nobody uses it after this.
        let _ = unsafe { FindCloseChangeNotification(self.0) };
    }
}
