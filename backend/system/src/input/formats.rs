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

fn read_memory(memory: HGLOBAL) -> Option<Vec<u8>> {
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
mod tests {
    use super::*;

    #[test]
    fn a_file_list_has_the_bytes_windows_documents() {
        let bytes = file_list(&[PathBuf::from(r"C:\a")]).unwrap();
        assert_eq!(bytes[..20], [20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(bytes[20..], [b'C', 0, b':', 0, b'\\', 0, b'a', 0, 0, 0, 0, 0]);
        assert_eq!(size_of::<DROPFILES>(), 20);
    }

    #[test]
    fn windows_reads_our_list_and_we_read_it_back() {
        // The last name has half a letter pair, which is not valid text but is a valid file name.
        let odd = OsString::from_wide(&[0x43, 0x3A, 0x5C, 0xD800, 0x61]);
        let mut files = vec![PathBuf::from(r"C:\one two.txt"), r"\\server\share\ü 日本.txt".into(), odd.into()];
        files.push(format!(r"C:\{}\{}", "long".repeat(50), "path".repeat(50)).into());
        let memory = shared_memory(&file_list(&files).unwrap()).unwrap();
        assert_eq!(read_file_list(*memory), files);
        assert!(read_file_list(*shared_memory(&file_list(&[]).unwrap()).unwrap()).is_empty());
    }

    #[test]
    fn other_apps_get_paths_without_our_prefix_and_never_another_file() {
        let bytes = |path: &str| file_list(&[PathBuf::from(path)]);
        assert_eq!(bytes(r"\\?\C:\a").unwrap(), bytes(r"C:\a").unwrap());
        assert_eq!(bytes(r"\\?\UNC\server\share\a").unwrap(), bytes(r"\\server\share\a").unwrap());
        // Other apps would drop the dot, and take the file `odd` instead.
        assert!(bytes(r"C:\a\odd.").is_err());
    }

    #[test]
    fn cut_and_copy_are_told_apart() {
        for cut in [true, false] {
            let effect = read_effect(*shared_memory(&wanted_effect(cut)).unwrap());
            assert_eq!(is_cut(effect), cut);
        }
        // What File Explorer writes for a copy and for a cut, and an app that writes nothing.
        assert!(!is_cut(Some(DROPEFFECT(5))));
        assert!(is_cut(Some(DROPEFFECT(2))));
        assert!(!is_cut(Some(DROPEFFECT(3))));
        assert!(!is_cut(None));
        assert_eq!(read_effect(*shared_memory(&[2, 0]).unwrap()).filter(|effect| effect.0 > 3), None);
    }
}
