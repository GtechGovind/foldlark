//! Turns the texts of the library into ours.

use std::{ffi::OsString, os::windows::ffi::OsStringExt, slice};

use windows::{
    Win32::Globalization::{CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar},
    core::PCWSTR,
};

/// Copies a text of the library.
///
/// # Safety
/// `text` is null, or ends with a zero.
pub unsafe fn wide(text: *const u16) -> Option<String> {
    // SAFETY: the caller promises it.
    (!text.is_null()).then(|| unsafe {
        OsString::from_wide(slice::from_raw_parts(text, PCWSTR(text).len())).to_string_lossy().into_owned()
    })
}

/// Old archives do not say which letters their bytes mean. Mostly they are those of the old command line.
pub fn from_old_windows(bytes: &[u8]) -> String {
    let mut text = vec![0; bytes.len()];
    // SAFETY: Windows gets the sizes of both, and one byte never gives more than one unit.
    let length =
        unsafe { MultiByteToWideChar(CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut text)) } as usize;
    String::from_utf16_lossy(text.get(..length).unwrap_or_default())
}
