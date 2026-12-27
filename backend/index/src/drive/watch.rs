//! Hears from Windows what changed below one folder.

use std::{
    collections::HashSet,
    ffi::OsString,
    fs::{File, OpenOptions},
    io,
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    time::Duration,
};

use backend_system::signal::{Signal, wait_any};

use windows::Win32::{
    Foundation::{ERROR_NOTIFY_ENUM_DIR, HANDLE},
    Storage::FileSystem::{
        FILE_ACTION_ADDED, FILE_ACTION_MODIFIED, FILE_ACTION_RENAMED_NEW_NAME, FILE_ACTION_RENAMED_OLD_NAME,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_ATTRIBUTES,
        FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        FILE_NOTIFY_CHANGE_SIZE, ReadDirectoryChangesW,
    },
    System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
};

/// 512 KB in units of four bytes, as Windows wants it aligned. Room for a few thousand changes.
const BUFFER: usize = 128 * 1024;
/// Windows keeps collecting while we pause, so other programs that write all the time wake us only this often.
const PAUSE: Duration = Duration::from_millis(500);
/// The shortest pause, for when so much changes that Windows' own buffer might run over.
const SHORT_PAUSE: Duration = Duration::from_millis(20);

/// What happened to one path below the watched folder.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Change {
    Added(PathBuf),
    RenamedFrom(PathBuf),
    RenamedTo(PathBuf),
    /// Its content, size, date or attributes changed.
    Written(PathBuf),
    /// Removed, or something else happened there.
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
    let mut pause = PAUSE;
    loop {
        let Some(length) = read_changes(&folder, &mut buffer, &done, stop, || !first || heard(Heard::Ready))? else {
            return Ok(());
        };
        first = false;
        let news = if length == 0 { Heard::Overflow } else { Heard::Changes(changes(&buffer)) };
        if !heard(news) {
            return Ok(());
        }
        // Fitted to how full it was, so that it never runs over while a lot is written for long.
        let is_filling = length == 0 || length as usize > size_of_val(buffer.as_slice()) / 4;
        pause = if is_filling { pause / 4 } else { pause * 2 }.clamp(SHORT_PAUSE, PAUSE);
        if stop.wait(pause) {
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
        let stopped = !go_on || wait_any(&[stop.handle(), done.handle()], None) == Some(0);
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
            FILE_ACTION_MODIFIED => Change::Written(path),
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
#[path = "../../tests/unit/drive/watch.rs"]
mod tests;
