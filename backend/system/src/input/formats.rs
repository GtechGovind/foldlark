//! Files as the bytes that File Explorer and other apps exchange.

use std::{
    ffi::OsString,
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
    ptr, slice,
};

use windows::{
    Win32::{
        Foundation::{E_OUTOFMEMORY, HGLOBAL},
        System::{
            DataExchange::RegisterClipboardFormatW,
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE},
        },
        UI::Shell::{DROPFILES, DragQueryFileW, HDROP},
    },
    core::{Owned, PCWSTR, Result},
};

use crate::operations::shell_path;

/// The bytes of `CF_HDROP`: a small header, then every path with an end mark, then one more mark.
///
/// Fails for a name that other apps would read as another file.
pub(super) fn file_list(files: &[PathBuf]) -> Result<Vec<u8>> {
    let start = size_of::<DROPFILES>() as u32;
    let mut bytes = Vec::new();
    // The header: where the paths start, a drop point that is not used, and "the text is UTF-16".
    for number in [start, 0, 0, 0, 1] {
        bytes.extend(number.to_le_bytes());
    }
    for file in files {
        bytes.extend(shell_path(file)?.as_os_str().encode_wide().chain([0]).flat_map(u16::to_le_bytes));
    }
    bytes.extend([0, 0]);
    Ok(bytes)
}

/// Reads the paths of a `CF_HDROP` made by any app.
pub(super) fn read_file_list(list: HGLOBAL) -> Vec<PathBuf> {
    let list = HDROP(list.0);
    // SAFETY: Windows checks the memory behind the handle, and each buffer has the length it gave.
    unsafe {
        let count = DragQueryFileW(list, u32::MAX, None);
        (0..count)
            .filter_map(|index| {
                let length = DragQueryFileW(list, index, None) as usize;
                let mut path = vec![0; length + 1];
                let length = DragQueryFileW(list, index, Some(&mut path)) as usize;
                Some(PathBuf::from(OsString::from_wide(path.get(..length).filter(|path| !path.is_empty())?)))
            })
            .collect()
    }
}

/// Reads a text that ends with a zero. `None` when it is longer than `most` units.
pub(super) fn read_text(text: HGLOBAL, most: usize) -> Option<String> {
    // SAFETY: Windows checks the handle. The text is read only up to the size of its memory, and while it is locked.
    unsafe {
        let count = GlobalSize(text) / size_of::<u16>();
        let start = GlobalLock(text).cast::<u16>();
        if start.is_null() {
            return None;
        }
        let units = slice::from_raw_parts(start, count.min(most + 1));
        let end = units.iter().position(|unit| *unit == 0).or((count <= most).then_some(count));
        let found = end.map(|end| String::from_utf16_lossy(&units[..end]));
        // It reports an error also when all went well.
        let _ = GlobalUnlock(text);
        found
    }
}

/// The bytes of `Preferred DropEffect`, which tell a paste to move or to copy.
pub(super) fn wanted_effect(cut: bool) -> [u8; 4] {
    let effect = if cut { DROPEFFECT_MOVE } else { DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0) };
    effect.0.to_le_bytes()
}

/// Whether the effect means that the files were cut. Without one, a paste copies.
pub(super) fn is_cut(effect: Option<DROPEFFECT>) -> bool {
    effect.is_some_and(|effect| effect.contains(DROPEFFECT_MOVE) && !effect.contains(DROPEFFECT_COPY))
}

pub(super) fn read_effect(memory: HGLOBAL) -> Option<DROPEFFECT> {
    let bytes = read_memory(memory)?;
    Some(DROPEFFECT(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?)))
}

/// Copies `bytes` into the kind of memory that apps can hand to each other.
pub(super) fn shared_memory(bytes: &[u8]) -> Result<Owned<HGLOBAL>> {
    // SAFETY: the memory has the size of `bytes`, and is locked while it is written.
    unsafe {
        let memory = Owned::new(GlobalAlloc(GMEM_MOVEABLE, bytes.len())?);
        let start = GlobalLock(*memory);
        if start.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), start.cast(), bytes.len());
        // It reports an error when the last lock is gone, which is what we want.
        let _ = GlobalUnlock(*memory);
        Ok(memory)
    }
}

pub(super) fn read_memory(memory: HGLOBAL) -> Option<Vec<u8>> {
    // SAFETY: the memory stays locked while it is copied, and Windows gives its size.
    unsafe {
        let start = GlobalLock(memory);
        if start.is_null() {
            return None;
        }
        let bytes = slice::from_raw_parts(start.cast::<u8>(), GlobalSize(memory)).to_vec();
        let _ = GlobalUnlock(memory);
        Some(bytes)
    }
}

/// The number Windows gives a format that has only a name.
pub(super) fn format_number(name: PCWSTR) -> io::Result<u16> {
    // SAFETY: the name is a fixed text.
    let number = unsafe { RegisterClipboardFormatW(name) };
    u16::try_from(number).ok().filter(|number| *number != 0).ok_or_else(io::Error::last_os_error)
}

#[cfg(test)]
#[path = "../../tests/unit/input/formats.rs"]
mod tests;
