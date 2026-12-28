//! Tabs and windows as they are written to disk, to bring them back after a restart.
//!
//! The file may be old, from a newer version or damaged, so everything read from it is checked and what
//! makes no sense is left out.

use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::Path,
};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use super::{Side, Visit};
use crate::{
    items::{ItemPath, SavedSelection},
    settings::WindowPlace,
};

/// More than this is a damaged file, not somebody's work.
const MOST_WINDOWS: usize = 20;
const MOST_TABS: usize = 200;
const MOST_CLOSED: usize = 25;
/// Of one pane, on both sides of the visit that is shown.
const MOST_STEPS: usize = 25;
/// A larger selection is not worth writing down again and again.
const MOST_SELECTED: usize = 500;

/// Everything that was open, and the tabs that were closed last.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSession {
    /// The one used last at the end.
    #[serde(deserialize_with = "those_we_know")]
    pub windows: Vec<SavedWindow>,
    /// The newest at the end.
    #[serde(deserialize_with = "those_we_know")]
    pub closed: Vec<ClosedTab>,
}

/// One window with its tabs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedWindow {
    pub place: Option<WindowPlace>,
    #[serde(deserialize_with = "those_we_know")]
    pub tabs: Vec<SavedTab>,
    pub active: usize,
    /// The name of the workspace that these tabs belong to.
    pub workspace: Option<String>,
}

/// One tab with the history of each of its panes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedTab {
    pub pinned: bool,
    /// Never empty in a tab that can be brought back.
    #[serde(deserialize_with = "those_we_know")]
    pub panes: Vec<SavedPane>,
    pub active: usize,
}

/// The places one pane has shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedPane {
    #[serde(deserialize_with = "those_we_know")]
    pub visits: Vec<Visit>,
    pub current: usize,
    pub side: Side,
}

/// A closed tab and its position in the window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClosedTab {
    pub tab: SavedTab,
    pub at: usize,
}

impl SavedSession {
    /// Reads the file. `None` when it is not one of ours.
    pub fn read(text: &[u8]) -> Option<Self> {
        let mut session: Self = serde_json::from_slice(text).ok()?;
        for window in &mut session.windows {
            window.tabs.retain(SavedTab::has_places);
            window.tabs.truncate(MOST_TABS);
        }
        session.windows.retain(|window| !window.tabs.is_empty());
        session.windows.truncate(MOST_WINDOWS);
        session.closed.retain(|closed| closed.tab.has_places());
        session.trim_closed();
        Some(session)
    }

    /// The text of the file. `None` never happens with what we make ourselves.
    pub fn write(&self) -> Option<Vec<u8>> {
        serde_json::to_vec(self).ok()
    }

    /// Remembers a closed tab, and forgets the oldest ones.
    pub fn add_closed(&mut self, tab: SavedTab, at: usize) {
        if tab.has_places() {
            self.closed.push(ClosedTab { tab, at });
            self.trim_closed();
        }
    }

    /// Turns all windows into closed tabs, for a start that shows something else.
    /// The tab that was in front is the newest.
    pub fn close_all(&mut self) {
        for window in std::mem::take(&mut self.windows) {
            let active = window.active;
            let mut tabs: Vec<_> = window.tabs.into_iter().enumerate().collect();
            tabs.sort_by_key(|(at, _)| *at == active);
            tabs.into_iter().for_each(|(at, tab)| self.add_closed(tab, at));
        }
    }

    fn trim_closed(&mut self) {
        let too_many = self.closed.len().saturating_sub(MOST_CLOSED);
        self.closed.drain(..too_many);
    }
}

impl SavedTab {
    pub(crate) fn has_places(&self) -> bool {
        self.panes.iter().any(|pane| !pane.visits.is_empty())
    }
}

impl SavedPane {
    /// The visits around the current one.
    pub(super) fn around(visits: &[Visit], current: usize) -> Self {
        let first = current.saturating_sub(MOST_STEPS);
        let end = visits.len().min(current + 1 + MOST_STEPS);
        let shorten = |visit: &Visit| {
            if visit.selection.names.len() <= MOST_SELECTED {
                return visit.clone();
            }
            let focused = visit.selection.focused.clone();
            Visit { selection: SavedSelection { names: Vec::new(), focused }, place: visit.place.clone(), ..*visit }
        };
        Self {
            visits: visits[first..end].iter().map(shorten).collect(),
            current: current - first,
            side: Side::default(),
        }
    }
}

/// Reads a list and leaves out the entries that this version does not know, such as a new kind of place.
pub(crate) fn those_we_know<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned>(
    from: D,
) -> Result<Vec<T>, D::Error> {
    let entries = Vec::<Value>::deserialize(from)?;
    Ok(entries.into_iter().filter_map(|entry| serde_json::from_value(entry).ok()).collect())
}

/// How a path is written, for a field that has one.
pub(crate) mod path {
    use super::*;

    pub fn serialize<S: Serializer>(path: &Path, to: S) -> Result<S::Ok, S::Error> {
        PathText::of(path).serialize(to)
    }

    /// Only full paths, because any other means whatever folder the program happens to be in.
    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<ItemPath, D::Error> {
        PathText::deserialize(from)?.full()
    }
}

/// The same for a path that may be missing.
pub(crate) mod maybe_path {
    use super::*;

    pub fn serialize<S: Serializer>(path: &Option<ItemPath>, to: S) -> Result<S::Ok, S::Error> {
        path.as_deref().map(PathText::of).serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Option<ItemPath>, D::Error> {
        Option::<PathText>::deserialize(from)?.map(PathText::full).transpose()
    }
}

/// A path is written as text, and as numbers in the rare case that its name is not valid text.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum PathText {
    Text(String),
    Units(Vec<u16>),
}

impl PathText {
    fn of(path: &Path) -> Self {
        match path.to_str() {
            Some(text) => Self::Text(text.into()),
            None => Self::Units(path.as_os_str().encode_wide().collect()),
        }
    }

    fn full<E: serde::de::Error>(self) -> Result<ItemPath, E> {
        let path: ItemPath = match self {
            Self::Text(text) => text.into(),
            Self::Units(units) => OsString::from_wide(&units).into(),
        };
        if path.is_absolute() { Ok(path) } else { Err(E::custom("not a full path")) }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/navigation/saved.rs"]
mod tests;
