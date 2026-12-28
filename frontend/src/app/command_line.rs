//! What the app was started for. Understands the same words as Windows' own explorer.exe.

use std::{ffi::OsString, path::PathBuf};

use backend_core::navigation::typed_path;
use backend_engine::{explorer::is_special, instance::Ask, private::ARGUMENT};

#[derive(Debug, PartialEq, Eq)]
pub enum Wish {
    /// For this copy, or for the one that runs already.
    App(Ask),
    /// Only File Explorer can show this place.
    Special(OsString),
    /// A window that remembers nothing, in a copy of its own.
    Private,
    /// Let folders open in File Explorer again, and end.
    GiveBack,
}

/// Reads the arguments without the program's own name. Looks only at the text, not at the disk.
pub fn read(arguments: impl Iterator<Item = OsString>) -> Wish {
    let arguments: Vec<OsString> = arguments.collect();
    match arguments.first().and_then(|first| first.to_str()) {
        Some("--background") => return Wish::App(Ask::Ready),
        Some(ARGUMENT) => return Wish::Private,
        Some("--give-back") => return Wish::GiveBack,
        _ => {}
    }
    let texts: Option<Vec<&str>> = arguments.iter().map(|text| text.to_str()).collect();
    match texts {
        Some(texts) => read_text(&texts.join(" ")),
        // A name that is not valid text is kept as it is.
        None => match arguments.into_iter().find_map(|text| std::path::absolute(text).ok()) {
            Some(folder) => Wish::App(Ask::Folder(folder)),
            None => Wish::App(Ask::Window),
        },
    }
}

/// Like explorer.exe: switches with commas between them, and then the place, which may have spaces and commas.
fn read_text(text: &str) -> Wish {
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
        return read_text(&rest[at..]);
    }
    let place = rest.trim_end_matches([' ', '"']);
    if place.is_empty() {
        return Wish::App(Ask::Window);
    }
    if is_special(place.as_ref()) {
        return Wish::Special(place.into());
    }
    let path = typed_path(place).or_else(|| std::path::absolute(place).ok()).unwrap_or_else(|| PathBuf::from(place));
    Wish::App(if select { Ask::Select(path) } else { Ask::Folder(path) })
}

#[cfg(test)]
#[path = "../../tests/unit/app/command_line.rs"]
mod tests;
