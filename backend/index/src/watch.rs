//! Hears from Windows what changed below one folder.

use std::{
    collections::HashSet,
    ffi::OsString,
    fs::{File, OpenOptions},
    io,
    os::windows::{
        ffi::OsStringExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Foundation::{ERROR_NOTIFY_ENUM_DIR, HANDLE, WAIT_OBJECT_0},
        Storage::FileSystem::{
            FILE_ACTION_ADDED, FILE_ACTION_MODIFIED, FILE_ACTION_RENAMED_NEW_NAME, FILE_ACTION_RENAMED_OLD_NAME,
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_ATTRIBUTES,
            FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
            FILE_NOTIFY_CHANGE_SIZE, ReadDirectoryChangesW,
        },
        System::{
            IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
            Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects},
        },
    },
    core::PCWSTR,
};

/// 64 KB in units of four bytes, as Windows wants it aligned. Network folders allow no more.
const BUFFER: usize = 16 * 1024;

/// What happened to one path below the watched folder.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Change {
    Added(PathBuf),
    RenamedFrom(PathBuf),
    RenamedTo(PathBuf),
    /// Removed, or its content, size, date or attributes changed.
    Touched(PathBuf),
}

/// One answer from Windows.
pub enum Heard {
    /// Watching has begun. Nothing after this moment is missed.
    Ready,
    Changes(Vec<Change>),
    /// Too much happened at once, so everything must be looked at again.
    Overflow,
}

/// A signal that ends a watch from another thread.
pub struct Signal(OwnedHandle);

impl Signal {
    pub fn new() -> io::Result<Self> {
        // SAFETY: no pointers are passed, and the new handle has no other owner.
        unsafe { Ok(Self(OwnedHandle::from_raw_handle(CreateEventW(None, true, false, PCWSTR::null())?.0))) }
    }

    pub fn set(&self) {
        // SAFETY: the handle is an open event. Setting it cannot fail then.
        let _ = unsafe { SetEvent(self.handle()) };
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }
}

/// Reports changes below `root` until `stop` is set or `heard` returns false.
/// An error means that the drive is gone or cannot be watched.
pub fn watch(root: &Path, stop: &Signal, heard: impl Fn(Heard) -> bool) -> io::Result<()> {
    let folder = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OVERLAPPED.0)
        .open(root)?;
    let done = Signal::new()?;
    let mut buffer = vec![0_u32; BUFFER];
    let mut first = true;
    loop {
        let Some(length) = read_changes(&folder, &mut buffer, &done, stop, || !first || heard(Heard::Ready))? else {
            return Ok(());
        };
        first = false;
        let news = if length == 0 { Heard::Overflow } else { Heard::Changes(changes(&buffer)) };
        if !heard(news) {
            return Ok(());
        }
    }
}

/// Waits for the next changes. `None` when told to stop, and zero bytes when there were too many.
fn read_changes(
    folder: &File,
    buffer: &mut [u32],
    done: &Signal,
    stop: &Signal,
    started: impl Fn() -> bool,
) -> io::Result<Option<u32>> {
    let handle = HANDLE(folder.as_raw_handle());
    let mut request = OVERLAPPED { hEvent: done.handle(), ..Default::default() };
    let filter = FILE_NOTIFY_CHANGE_FILE_NAME
        | FILE_NOTIFY_CHANGE_DIR_NAME
        | FILE_NOTIFY_CHANGE_ATTRIBUTES
        | FILE_NOTIFY_CHANGE_SIZE
        | FILE_NOTIFY_CHANGE_LAST_WRITE;
    // SAFETY: `buffer` and `request` stay in place until this function returns, and it returns
    // only after Windows has finished with them: every path below waits for the result.
    unsafe {
        let started_well = ReadDirectoryChangesW(
            handle,
            buffer.as_mut_ptr().cast(),
            size_of_val(buffer) as u32,
            true,
            filter,
            None,
            Some(&raw mut request),
            None,
        );
        if let Err(error) = started_well {
            return if error.code() == ERROR_NOTIFY_ENUM_DIR.to_hresult() { Ok(Some(0)) } else { Err(error.into()) };
        }
        let go_on = started();
        let stopped =
            !go_on || WaitForMultipleObjects(&[stop.handle(), done.handle()], false, INFINITE) == WAIT_OBJECT_0;
        if stopped {
            // Fails only when the request has just finished by itself.
            let _ = CancelIoEx(handle, Some(&raw const request));
        }
        let mut length = 0;
        match GetOverlappedResult(handle, &raw const request, &raw mut length, true) {
            _ if stopped => Ok(None),
            Ok(()) => Ok(Some(length)),
            Err(error) if error.code() == ERROR_NOTIFY_ENUM_DIR.to_hresult() => Ok(Some(0)),
            Err(error) => Err(error.into()),
        }
    }
}

/// Unpacks what Windows wrote: distance to the next record, action, name length in bytes, name.
fn changes(buffer: &[u32]) -> Vec<Change> {
    let mut changes = Vec::new();
    // A file that is written slowly is reported many times. Once is enough until something is renamed.
    let mut seen = HashSet::new();
    let mut rest = buffer;
    while let [next, action, length, name @ ..] = rest {
        let units: Vec<u16> =
            name.iter().flat_map(|two| [*two as u16, (*two >> 16) as u16]).take(*length as usize / 2).collect();
        let path = PathBuf::from(OsString::from_wide(&units));
        let change = match windows::Win32::Storage::FileSystem::FILE_ACTION(*action) {
            FILE_ACTION_ADDED => Change::Added(path),
            FILE_ACTION_RENAMED_OLD_NAME => Change::RenamedFrom(path),
            FILE_ACTION_RENAMED_NEW_NAME => Change::RenamedTo(path),
            _ => Change::Touched(path),
        };
        if matches!(change, Change::RenamedTo(_)) {
            seen.clear();
        }
        if *action != FILE_ACTION_MODIFIED.0 || seen.insert(change.clone()) {
            changes.push(change);
        }
        match (*next as usize / 4, rest.get(*next as usize / 4..)) {
            (0, _) | (_, None) => break,
            (_, Some(following)) => rest = following,
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, fs, time::Duration};

    #[test]
    fn too_many_changes_at_once_are_reported_as_overflow() {
        let folder = std::env::temp_dir().join(format!("index-overflow-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let overflow = Cell::new(false);
        watch(&folder, &Signal::new().unwrap(), |heard| {
            match heard {
                Heard::Ready => fs::write(folder.join("first"), "").unwrap(),
                // Nobody listens while these are made, so they do not fit in Windows' own buffer.
                Heard::Changes(_) => {
                    (0..1000).for_each(|number| fs::write(folder.join(format!("{number:0>100}")), "").unwrap());
                    std::thread::sleep(Duration::from_millis(50));
                }
                Heard::Overflow => overflow.set(true),
            }
            !overflow.get()
        })
        .unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert!(overflow.get());
    }
}
