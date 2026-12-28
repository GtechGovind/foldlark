//! What the app was started for. Understands the same words as Windows' own explorer.exe.

use std::{ffi::OsString, path::PathBuf};

use backend_engine::{explorer::explorer_words, instance::Ask, places::known, private::ARGUMENT};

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
        Some("--import") => return Wish::App(Ask::Import),
        Some(ARGUMENT) => return Wish::Private,
        Some("--give-back") => return Wish::GiveBack,
        _ => {}
    }
    let texts: Option<Vec<&str>> = arguments.iter().map(|text| text.to_str()).collect();
    match texts {
        Some(texts) => match explorer_words(&texts.join(" ")) {
            Ok(ask) => Wish::App(ask),
            // We have a page for some of them. The name goes the way of a folder, also to a copy that runs already.
            Err(place) if place.to_str().and_then(known).is_some() => Wish::App(Ask::Folder(PathBuf::from(place))),
            Err(place) => Wish::Special(place),
        },
        // A name that is not valid text is kept as it is.
        None => match arguments.into_iter().find_map(|text| std::path::absolute(text).ok()) {
            Some(folder) => Wish::App(Ask::Folder(folder)),
            None => Wish::App(Ask::Window),
        },
    }
}

#[cfg(test)]
#[path = "../../tests/unit/app/command_line.rs"]
mod tests;
