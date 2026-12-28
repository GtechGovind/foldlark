//! Understands the same words as Windows' own explorer.exe, such as `/select,C:\a.txt`.

use std::{ffi::OsString, path::PathBuf};

use backend_core::navigation::typed_path;

use super::{instance::Ask, is_special};

/// Reads switches with commas between them, and then the place, which may have spaces and commas. Looks only
/// at the text, not at the disk. The error is a place that only File Explorer can show.
pub fn explorer_words(text: &str) -> Result<Ask, OsString> {
    let mut rest = text;
    let mut select = false;
    loop {
        rest = rest.trim_start_matches([' ', ',', '"']);
        let end = rest.find([',', ' ']).unwrap_or(rest.len());
        match rest[..end].to_ascii_lowercase().as_str() {
            "/select" => select = true,
            "/e" | "/n" | "/root" | "/separate" => {}
            _ => break,
        }
        rest = &rest[end..];
    }
    // In "/root,C:\a,/select,C:\a\b" the last place counts.
    if let Some(at) = rest.to_ascii_lowercase().rfind(",/select,") {
        return explorer_words(&rest[at..]);
    }
    let place = rest.trim_end_matches([' ', '"']);
    if place.is_empty() {
        return Ok(Ask::Window);
    }
    if is_special(place.as_ref()) {
        return Err(place.into());
    }
    // The parts one by one, because Windows keeps a slash at the end.
    let from_here = || Some(std::path::absolute(place).ok()?.components().collect());
    let path = typed_path(place).or_else(from_here).unwrap_or_else(|| PathBuf::from(place));
    Ok(if select { Ask::Select(path) } else { Ask::Folder(path) })
}
