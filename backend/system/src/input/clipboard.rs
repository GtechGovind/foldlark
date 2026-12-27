//! Copies and cuts files so that every app can paste them, and reads what other apps copied.

use std::{path::PathBuf, thread, time::Duration};

use windows::{
    Win32::{
        Foundation::{HANDLE, HGLOBAL},
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
                SetClipboardData,
            },
            Ole::CF_HDROP,
        },
        UI::Shell::CFSTR_PREFERREDDROPEFFECT,
    },
    core::{Error, Owned},
};

use super::formats::{file_list, format_number, is_cut, read_effect, read_file_list, shared_memory, wanted_effect};

/// Other apps hold the clipboard for a moment only. In all we wait less than one frame.
const TRIES: u32 = 4;
const BETWEEN_TRIES: Duration = Duration::from_millis(3);

const FILES: u32 = CF_HDROP.0 as u32;

/// Why files could not be put on the clipboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardError {
    /// Another app is using the clipboard and did not let go in time.
    Busy,
    NoFiles,
    Failed,
}

impl ClipboardError {
    /// The fixed text for logs and for looking up what to tell the user.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Busy => "clipboard_busy",
            Self::NoFiles => "nothing_selected",
            Self::Failed => "failed",
        }
    }
}

impl From<Error> for ClipboardError {
    fn from(_: Error) -> Self {
        Self::Failed
    }
}

/// Puts `files` on the clipboard. With `cut`, the app that pastes them moves them.
pub fn put_on_clipboard(files: &[PathBuf], cut: bool) -> Result<(), ClipboardError> {
    if files.is_empty() {
        return Err(ClipboardError::NoFiles);
    }
    // All that can fail comes first, so a failure keeps what was on the clipboard.
    let list = shared_memory(&file_list(files)?)?;
    let effect = shared_memory(&wanted_effect(cut))?;
    let effect_format = effect_format()?;
    let _open = Open::new().ok_or(ClipboardError::Busy)?;
    // SAFETY: the clipboard is open for this thread until `_open` ends.
    unsafe { EmptyClipboard() }?;
    // The effect goes first: with the files alone, a cut would turn into a copy without a word.
    give(effect_format, effect)?;
    give(FILES, list)
}

/// The files on the clipboard, and whether they were cut. An app that answers slowly can make this wait.
pub fn files_on_clipboard() -> Option<(Vec<PathBuf>, bool)> {
    let open = has_files_on_clipboard().then(Open::new)??;
    read(&open)
}

fn read(_: &Open) -> Option<(Vec<PathBuf>, bool)> {
    let files = read_file_list(data(FILES)?);
    let cut = is_cut(effect_format().ok().and_then(data).and_then(read_effect));
    (!files.is_empty()).then_some((files, cut))
}

/// Whether there is something to paste. This is quick and never waits.
pub fn has_files_on_clipboard() -> bool {
    // SAFETY: takes a plain number.
    unsafe { IsClipboardFormatAvailable(FILES) }.is_ok()
}

/// Takes cut files off the clipboard after they were moved, so that they cannot be pasted twice.
/// Does nothing when something else is there by now.
pub fn clear_cut_files(moved: &[PathBuf]) {
    // Looked at and emptied in one go, so that nothing another app copies in between is lost.
    if let Some(open) = Open::new()
        && read(&open).is_some_and(|(files, cut)| cut && files == moved)
    {
        // SAFETY: the clipboard is open for this thread. When it fails, the next paste says that
        // the files are gone.
        let _ = unsafe { EmptyClipboard() };
    }
}

fn effect_format() -> Result<u32, ClipboardError> {
    format_number(CFSTR_PREFERREDDROPEFFECT).map(u32::from).map_err(|_| ClipboardError::Failed)
}

/// Hands `memory` to the clipboard. The caller has it open.
fn give(format: u32, memory: Owned<HGLOBAL>) -> Result<(), ClipboardError> {
    // SAFETY: the memory is ours, and is not used again once Windows has it.
    unsafe { SetClipboardData(format, Some(HANDLE(memory.0))) }?;
    std::mem::forget(memory);
    Ok(())
}

/// What the clipboard holds in one format. It stays with the clipboard, so use it only while it is open.
fn data(format: u32) -> Option<HGLOBAL> {
    // SAFETY: the callers have the clipboard open.
    unsafe { GetClipboardData(format) }.ok().map(|handle| HGLOBAL(handle.0))
}

/// The clipboard, open for this thread. Closed again when dropped.
struct Open;

impl Open {
    fn new() -> Option<Self> {
        for number in 0..TRIES {
            if number > 0 {
                thread::sleep(BETWEEN_TRIES);
            }
            // SAFETY: balanced by `drop`.
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Some(Self);
            }
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: `new` opened it on this thread. There is nothing to do when closing fails.
        let _ = unsafe { CloseClipboard() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_to_copy_keeps_the_clipboard_as_it_is() {
        // This returns before the clipboard is touched. Tests never use the real one.
        assert_eq!(put_on_clipboard(&[], true), Err(ClipboardError::NoFiles));
    }

    #[test]
    fn a_failed_allocation_has_a_code() {
        assert_eq!(ClipboardError::from(Error::empty()).code(), "failed");
    }
}
