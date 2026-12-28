//! Asks Windows for the changes in one folder.

use super::{
    FolderError,
    joined::Joined,
    path::open_folder,
    records::{Buffer, name_at, records, u32_at},
};
use crate::drives::Leaving;
use std::{
    fs::File,
    mem::offset_of,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
};
use windows::{
    Win32::{
        Foundation::{ERROR_IO_INCOMPLETE, ERROR_NOTIFY_ENUM_DIR, HANDLE},
        Storage::FileSystem::*,
        System::{
            IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
            Threading::CreateEventW,
        },
    },
    core::PCWSTR,
};

/// Network drives refuse more than this.
const CHANGES_SIZE: usize = 64 * 1024;
/// Room for the longest path Windows has, and its length.
const PLACE_SIZE: usize = 64 * 1024 + 8;

pub struct Listener {
    folder: File,
    /// Windows writes to these two while a request is waiting, so they never move.
    request: Box<OVERLAPPED>,
    changes: Buffer,
    waiting: bool,
    /// Hears about folders inside this one too.
    below: bool,
    /// Signalled when changes arrive. Kept open for `request`.
    arrived: OwnedHandle,
    place: Buffer,
    first_place: Vec<u16>,
}

impl Listener {
    /// With `below`, folders inside this one are heard too, at any depth.
    pub fn open(folder: &Path, below: bool) -> Result<Self, FolderError> {
        let folder = open_folder(folder, FILE_FLAG_OVERLAPPED)?;
        // SAFETY: a new event without a name. Nothing else owns the handle.
        let arrived = unsafe { OwnedHandle::from_raw_handle(CreateEventW(None, true, false, PCWSTR::null())?.0) };
        let mut listener = Self {
            folder,
            request: Box::new(OVERLAPPED { hEvent: HANDLE(arrived.as_raw_handle()), ..Default::default() }),
            changes: Buffer::new(CHANGES_SIZE),
            waiting: false,
            below,
            arrived,
            place: Buffer::new(PLACE_SIZE),
            first_place: Vec::new(),
        };
        listener.first_place = listener.current_place().to_vec();
        listener.ask()?;
        Ok(listener)
    }

    /// Hears that the drive is about to be ejected. Drop this listener before it.
    pub fn leaving(&self) -> Option<Leaving> {
        Leaving::of(&self.folder)
    }

    /// Is set when changes have arrived and can be taken.
    pub fn arrived(&self) -> HANDLE {
        HANDLE(self.arrived.as_raw_handle())
    }

    /// Adds the changes that have arrived to `joined`. Never waits.
    pub fn take(&mut self, joined: &mut Joined) -> Result<(), FolderError> {
        let mut bytes = 0;
        // SAFETY: `request` belongs to the one request made in `ask`.
        let result = unsafe { GetOverlappedResult(self.handle(), &raw const *self.request, &mut bytes, false) };
        if result.as_ref().is_err_and(|error| error.code() == ERROR_IO_INCOMPLETE.to_hresult()) {
            return Ok(());
        }
        self.waiting = false;
        match result {
            Err(error) if error.code() == ERROR_NOTIFY_ENUM_DIR.to_hresult() => bytes = 0,
            other => other?,
        }
        if bytes == 0 {
            joined.lost_some();
        } else {
            for record in records(self.changes.units()) {
                let length = u32_at(record, offset_of!(FILE_NOTIFY_INFORMATION, FileNameLength));
                let name = name_at(record, offset_of!(FILE_NOTIFY_INFORMATION, FileName), length);
                joined.add(FILE_ACTION(u32_at(record, offset_of!(FILE_NOTIFY_INFORMATION, Action))), name);
            }
        }
        self.ask()
    }

    /// Moving a folder to the Recycle Bin is a rename, which Windows does not report to its watchers.
    pub fn was_moved(&mut self) -> bool {
        let first = std::mem::take(&mut self.first_place);
        let now = self.current_place();
        // Empty means a network drive did not answer. That is not a move.
        let moved = !first.is_empty() && !now.is_empty() && now != first;
        self.first_place = first;
        moved
    }

    /// Where the open folder is now, or nothing when the drive cannot tell. Does not touch the disk.
    fn current_place(&mut self) -> &[u16] {
        let (pointer, size) = (self.place.pointer(), self.place.size());
        // SAFETY: the handle is open, and the pointer and size describe one buffer we own.
        if unsafe { GetFileInformationByHandleEx(self.handle(), FileNameInfo, pointer, size) }.is_err() {
            return &[];
        }
        let units = self.place.units();
        let start = offset_of!(FILE_NAME_INFO, FileName) / 2;
        units.get(start..start + u32_at(units, 0) as usize / 2).unwrap_or_default()
    }

    fn ask(&mut self) -> Result<(), FolderError> {
        let what = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_ATTRIBUTES
            | FILE_NOTIFY_CHANGE_SIZE
            | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let (pointer, size) = (self.changes.pointer(), self.changes.size());
        // SAFETY: both pieces of memory live on the heap until the request ends. `drop` waits for that.
        unsafe {
            ReadDirectoryChangesW(
                self.handle(),
                pointer,
                size,
                self.below,
                what,
                None,
                Some(&raw mut *self.request),
                None,
            )?;
        }
        self.waiting = true;
        Ok(())
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.folder.as_raw_handle())
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if self.waiting {
            let request = &raw const *self.request;
            // SAFETY: the request is still waiting, and its memory is freed only after this returns.
            // Both results are ignored: the request has ended either way.
            unsafe {
                let _ = CancelIoEx(self.handle(), Some(request));
                let _ = GetOverlappedResult(self.handle(), request, &mut 0, true);
            }
        }
    }
}
