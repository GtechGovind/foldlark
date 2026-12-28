//! What a copy of the app, or the command in a terminal, asks the running copy, and how it answers.
//!
//! A kind is never given another meaning. A copy that does not know one ends the talk without an answer.

use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
};

/// What is asked, how new the program is, and the longest path Windows knows with an action before it.
pub(super) const MAX_MESSAGE: usize = 1 + size_of::<u64>() + 2 * (1 + MAX_NAME + 1 + 32_767);
/// The longest name of an action and the longest reason, in letters.
const MAX_NAME: usize = 64;

/// Answers: the running copy does it, it ends so that the newer program can, or it cannot do it and says why.
const TAKEN: u8 = 1;
const LEAVING: u8 = 2;
const REFUSED: u8 = 3;
/// The answer and its reason.
pub(super) const MAX_ANSWER: usize = 1 + MAX_NAME;

/// What a start of the program is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Window,
    /// Show this folder.
    Folder(PathBuf),
    /// Show the folder that holds this item, with the item selected.
    Select(PathBuf),
    /// Only be ready in the background.
    Ready,
    /// Bring photos from a camera.
    Import,
    /// Like [`Ask::Folder`] and [`Ask::Select`], but `place` counts and not the user's setting.
    OpenIn {
        path: PathBuf,
        select: bool,
        place: Where,
    },
    /// Do what the action with this name does in the window used last.
    Run {
        action: String,
        /// Only when exactly this item is selected.
        on: Option<PathBuf>,
    },
}

/// Where something opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    Tab,
    Window,
    /// Beside what the window shows now.
    OtherPane,
}

const PLACES: [Where; 3] = [Where::Tab, Where::Window, Where::OtherPane];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Taken,
    Leaving,
    /// A short fixed code, such as "nothing_selected".
    Refused(String),
}

pub(super) fn to_message(ask: &Ask, date: u64) -> Vec<u8> {
    let path = |path: &PathBuf| path.as_os_str().encode_wide().collect::<Vec<_>>();
    let (kind, units) = match ask {
        Ask::Window => (0, Vec::new()),
        Ask::Folder(folder) => (1, path(folder)),
        Ask::Select(item) => (2, path(item)),
        Ask::Ready => (3, Vec::new()),
        Ask::Import => (6, Vec::new()),
        Ask::OpenIn { path: item, select, place } => {
            let how = [*place as u8, u8::from(*select)];
            (4, [vec![u16::from_le_bytes(how)], path(item)].concat())
        }
        Ask::Run { action, on } => {
            let name = action.encode_utf16().chain([0]).collect();
            (5, [name, on.as_ref().map(path).unwrap_or_default()].concat())
        }
    };
    let mut message = vec![kind];
    message.extend(date.to_le_bytes());
    message.extend(units.into_iter().flat_map(u16::to_le_bytes));
    message
}

/// `None` when the message makes no sense, or only to a newer program.
pub(super) fn from_message(message: &[u8]) -> Option<(Ask, u64)> {
    let (kind, rest) = message.split_first()?;
    let (date, text) = rest.split_first_chunk()?;
    let (units, odd) = text.as_chunks::<2>();
    if !odd.is_empty() {
        return None;
    }
    let units: Vec<u16> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    let path = |units: &[u16]| (!units.is_empty()).then(|| PathBuf::from(OsString::from_wide(units)));
    let ask = match kind {
        0 if units.is_empty() => Ask::Window,
        1 => Ask::Folder(path(&units)?),
        2 => Ask::Select(path(&units)?),
        3 if units.is_empty() => Ask::Ready,
        4 => {
            let (how, item) = units.split_first()?;
            let [place, select @ (0 | 1)] = how.to_le_bytes() else { return None };
            let place = *PLACES.get(usize::from(place))?;
            Ask::OpenIn { path: path(item)?, select: select == 1, place }
        }
        5 => {
            let end = units.iter().position(|unit| *unit == 0).filter(|end| (1..=MAX_NAME).contains(end))?;
            Ask::Run { action: String::from_utf16(&units[..end]).ok()?, on: path(&units[end + 1..]) }
        }
        6 if units.is_empty() => Ask::Import,
        _ => return None,
    };
    Some((ask, u64::from_le_bytes(*date)))
}

impl Answer {
    pub(super) fn to_bytes(&self) -> Vec<u8> {
        match self {
            Self::Taken => vec![TAKEN],
            Self::Leaving => vec![LEAVING],
            Self::Refused(code) => [&[REFUSED], &code.as_bytes()[..code.len().min(MAX_NAME)]].concat(),
        }
    }

    pub(super) fn from_bytes(bytes: &[u8]) -> Option<Self> {
        match bytes.split_first()? {
            (&LEAVING, _) => Some(Self::Leaving),
            (&REFUSED, code) => Some(Self::Refused(String::from_utf8(code.to_vec()).ok()?)),
            // Also what a newer copy may say one day: it answered, so it is there and took care of it.
            _ => Some(Self::Taken),
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/shell/message.rs"]
mod tests;
