//! Understands what was typed after `foldlark`: its own options, and the words of explorer.exe.

use std::{
    ffi::{OsStr, OsString},
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
};

use backend_core::actions::{Action, action_named};
use backend_system::shell::{
    explorer_words,
    instance::{Ask, Where},
};

use crate::{
    app::Trouble,
    texts::{t, t_with},
};

#[derive(Debug, PartialEq)]
pub enum Wish {
    Help,
    Version,
    Actions,
    /// Whether terminals find this command from every folder.
    Everywhere(bool),
    /// Only File Explorer can show this place.
    Special(OsString),
    Do(Task),
}

/// First something is opened, then an action runs on it. One of them may be missing.
#[derive(Debug)]
pub struct Task {
    pub open: Option<Ask>,
    pub run: Option<&'static Action>,
}

impl PartialEq for Task {
    fn eq(&self, other: &Self) -> bool {
        self.open == other.open && self.run.map(|action| action.id) == other.run.map(|action| action.id)
    }
}

/// Why the words make no sense.
#[derive(Debug, PartialEq, Eq)]
pub enum Wrong {
    Option(String),
    Action(String),
    ActionMissing,
    TwoPlaces,
    PathMissing,
}

impl Wrong {
    pub fn text(&self) -> String {
        match self {
            Self::Option(option) => t_with("command.wrong.option", option),
            Self::Action(name) => t_with("command.wrong.action", name),
            Self::ActionMissing => t("command.wrong.action_missing").into(),
            Self::TwoPlaces => t("command.wrong.two_places").into(),
            Self::PathMissing => t("command.wrong.path_missing").into(),
        }
    }
}

/// Reads the arguments without the program's own name. Looks only at the text, not at the disk.
pub fn read(arguments: impl Iterator<Item = OsString>) -> Result<Wish, Wrong> {
    let (mut select, mut place, mut run) = (false, None, None);
    let mut path: Vec<OsString> = Vec::new();
    let mut options_end = false;
    let mut arguments = arguments.flat_map(split_at_quote);
    while let Some(argument) = arguments.next() {
        let option = argument.to_str().filter(|text| !options_end && text.starts_with('-') && text.len() > 1);
        let mut open_in = |new| match place.replace(new) {
            Some(old) if old != new => Err(Wrong::TwoPlaces),
            _ => Ok(()),
        };
        match option {
            None => path.push(argument),
            Some("--") => options_end = true,
            Some("-h" | "--help") => return Ok(Wish::Help),
            Some("-V" | "--version") => return Ok(Wish::Version),
            Some("--actions") => return Ok(Wish::Actions),
            Some("--add-to-path") => return Ok(Wish::Everywhere(true)),
            Some("--remove-from-path") => return Ok(Wish::Everywhere(false)),
            Some("-s" | "--select") => select = true,
            Some("-t" | "--tab") => open_in(Where::Tab)?,
            Some("-w" | "--window") => open_in(Where::Window)?,
            Some("-p" | "--pane") => open_in(Where::OtherPane)?,
            Some("-r" | "--run") => {
                let name = arguments.next().ok_or(Wrong::ActionMissing)?;
                let name = name.to_string_lossy();
                run = Some(action_named(&name).ok_or_else(|| Wrong::Action(name.into_owned()))?);
            }
            Some(other) => return Err(Wrong::Option(other.into())),
        }
    }
    let open = match read_path(&path).map_err(Wish::Special) {
        Ok(Ask::Folder(path)) => at(path, select, place),
        Ok(Ask::Select(path)) => at(path, true, place),
        Err(special) => return Ok(special),
        // Without a path only a window can open.
        _ if select || !matches!(place, None | Some(Where::Window)) => return Err(Wrong::PathMissing),
        _ if run.is_some() && place.is_none() && path.is_empty() => {
            return Ok(Wish::Do(Task { open: None, run }));
        }
        _ => Ask::Window,
    };
    Ok(Wish::Do(Task { open: Some(open), run }))
}

/// Without a `place` the setting of the user counts.
fn at(path: PathBuf, select: bool, place: Option<Where>) -> Ask {
    match place {
        Some(place) => Ask::OpenIn { path, select, place },
        None if select => Ask::Select(path),
        None => Ask::Folder(path),
    }
}

/// A path without quotes arrives in pieces, because it is split at its spaces.
fn read_path(pieces: &[OsString]) -> Result<Ask, OsString> {
    let whole = pieces.join(OsStr::new(" "));
    match whole.to_str() {
        Some(text) => explorer_words(text),
        // A name that is not valid text is kept as it is.
        None => Ok(Ask::Folder(std::path::absolute(&whole).unwrap_or_else(|_| PathBuf::from(whole)))),
    }
}

/// In `"C:\a b\" --tab` Windows takes the last quote as a part of the name, and all that follows too.
/// A real path never has a quote, so what comes after it are the next arguments.
fn split_at_quote(argument: OsString) -> Vec<OsString> {
    let units: Vec<u16> = argument.encode_wide().collect();
    let mut parts = units.splitn(2, |unit| *unit == u16::from(b'"'));
    let first = parts.next().unwrap_or_default();
    let Some(rest) = parts.next() else { return vec![argument] };
    let rest = rest.split(|unit| b" \"".map(u16::from).contains(unit)).filter(|word| !word.is_empty());
    std::iter::once(first).chain(rest).map(OsString::from_wide).collect()
}

/// Looks at the disk: something that is not there is refused, and a file is shown in its folder.
pub fn look(ask: Ask) -> Result<Ask, Trouble> {
    let (path, select) = match &ask {
        Ask::Folder(path) | Ask::OpenIn { path, select: false, .. } => (path, false),
        Ask::Select(path) | Ask::OpenIn { path, select: true, .. } => (path, true),
        Ask::Window | Ask::Import | Ask::Ready | Ask::Run { .. } => return Ok(ask),
    };
    let found = if select { path.symlink_metadata() } else { path.metadata() };
    let is_file = match found {
        Ok(found) => found.is_file(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Trouble::NotFound(path.clone())),
        // Such as a locked drive. The app says what is wrong with it.
        Err(_) => false,
    };
    Ok(match ask {
        Ask::Folder(path) if is_file => Ask::Select(path),
        Ask::OpenIn { path, select: false, place } if is_file => Ask::OpenIn { path, select: true, place },
        ask => ask,
    })
}

#[cfg(test)]
#[path = "../tests/unit/words.rs"]
mod tests;
