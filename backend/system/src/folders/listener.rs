//! Asks Windows for the changes in one folder.

use super::{
    FolderError,
    joined::Joined,
    path::open_folder,
    records::{Buffer, name_at, records, u32_at},
};
use std::{
    fs::File,
    mem::offset_of,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{ERROR_IO_INCOMPLETE, ERROR_NOTIFY_ENUM_DIR, HANDLE, WAIT_TIMEOUT},
        Storage::FileSystem::*,
        System::{
            IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED},
            Threading::CreateEventW,
        },
    },
    core::{HRESULT, PCWSTR},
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
    /// Signalled when changes arrive. Kept open for `request`.
    _arrived: OwnedHandle,
    place: Buffer,
    first_place: Vec<u16>,
}

impl Listener {
    pub fn open(folder: &Path) -> Result<Self, FolderError> {
        let folder = open_folder(folder, FILE_FLAG_OVERLAPPED)?;
        // SAFETY: a new event without a name. Nothing else owns the handle.
        let arrived = unsafe { OwnedHandle::from_raw_handle(CreateEventW(None, true, false, PCWSTR::null())?.0) };
        let mut listener = Self {
            folder,
            request: Box::new(OVERLAPPED { hEvent: HANDLE(arrived.as_raw_handle()), ..Default::default() }),
            changes: Buffer::new(CHANGES_SIZE),
            waiting: false,
            _arrived: arrived,
            place: Buffer::new(PLACE_SIZE),
            first_place: Vec::new(),
        };
        listener.first_place = listener.current_place().to_vec();
        listener.ask()?;
        Ok(listener)
    }

    /// Adds changes to `joined` as they arrive. Returns false when none came within `limit`.
    pub fn wait(&mut self, limit: Duration, joined: &mut Joined) -> Result<bool, FolderError> {
        let mut bytes = 0;
        // Rounded up, or the last part of a millisecond would be spent asking over and over.
        let limit = u32::try_from(limit.as_micros().div_ceil(1000)).unwrap_or(u32::MAX);
        // SAFETY: `request` belongs to the one request made in `ask`.
        let result =
            unsafe { GetOverlappedResultEx(self.handle(), &raw const *self.request, &mut bytes, limit, false) };
        let timed_out = [HRESULT::from_win32(WAIT_TIMEOUT.0), ERROR_IO_INCOMPLETE.to_hresult()];
        if result.as_ref().is_err_and(|error| timed_out.contains(&error.code())) {
            return Ok(false);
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
        self.ask()?;
        Ok(true)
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
            ReadDirectoryChangesW(self.handle(), pointer, size, false, what, None, Some(&raw mut *self.request), None)?;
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
