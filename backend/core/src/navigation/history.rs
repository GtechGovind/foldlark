//! Back, Forward and Up for one pane.

use serde::{Deserialize, Serialize};
use std::path::{Component, Path, Prefix};

use super::{SavedPane, saved, server_name};
use crate::{
    items::{ItemPath, SavedSelection},
    organise::Listed,
};

/// Something a pane can show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Home,
    Settings,
    RecycleBin,
    #[serde(with = "saved::path")]
    Folder(ItemPath),
    /// All photos and videos of the user's photo folders, by date.
    Photos,
    /// Files and folders from many places.
    List(Listed),
    /// A page of its own.
    Tool(Tool),
}

/// Such a page, and what it is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    /// All drives with their space.
    ThisPc,
    Network,
    Libraries,
    ControlPanel,
    /// Brings photos from a camera, a phone or a memory card.
    Import,
    /// Files and folders that came, went or got a new name.
    Changes,
    /// What fills a drive, by its letter. Without one, the drive Windows runs from.
    Space(Option<char>),
    /// Files with the same content, in this folder and everything below it.
    Duplicates(#[serde(with = "saved::path")] ItemPath),
    /// Two folders beside each other.
    Compare(#[serde(with = "saved::path")] ItemPath, #[serde(with = "saved::path")] ItemPath),
    /// Two folders that should hold the same.
    Sync(#[serde(with = "saved::path")] ItemPath, #[serde(with = "saved::path")] ItemPath),
    /// Two files side by side.
    Files(#[serde(with = "saved::path")] ItemPath, #[serde(with = "saved::path")] ItemPath),
}

impl Tool {
    /// The folder it was opened from, if it is about files.
    pub fn folder(&self) -> Option<&Path> {
        match self {
            Self::Duplicates(folder) | Self::Compare(folder, _) | Self::Sync(folder, _) => Some(folder),
            Self::Files(file, _) => Some(file.parent().unwrap_or(file)),
            Self::ThisPc
            | Self::Network
            | Self::Libraries
            | Self::ControlPanel
            | Self::Import
            | Self::Changes
            | Self::Space(_) => None,
        }
    }
}

impl Place {
    /// Whether each row has a path of its own, because its items come from many folders.
    pub fn is_gathered(&self) -> bool {
        matches!(self, Self::RecycleBin | Self::Photos | Self::List(_))
    }

    /// Whether it shows files, not a page of its own.
    pub fn has_files(&self) -> bool {
        !matches!(self, Self::Home | Self::Settings | Self::Tool(_))
    }
}

/// A visited place and how the user left it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Visit {
    pub place: Place,
    /// How far down the list was, in pixels that do not depend on the screen.
    #[serde(default)]
    pub scroll: f32,
    #[serde(default)]
    pub selection: SavedSelection,
}

impl Visit {
    fn new(place: Place) -> Self {
        Self { place, scroll: 0.0, selection: SavedSelection::default() }
    }
}

/// The places one pane has shown, and which of them it shows now.
///
/// Call [`Self::leave`] before moving, so that coming back finds everything as it was.
#[derive(Clone, Debug)]
pub struct History {
    /// Never empty.
    visits: Vec<Visit>,
    current: usize,
}

impl History {
    /// A history that starts at `place`.
    pub fn new(place: Place) -> Self {
        Self { visits: vec![Visit::new(place)], current: 0 }
    }

    /// The history of a pane that was saved. `None` when nothing in it can be shown.
    pub fn restore(saved: SavedPane) -> Option<Self> {
        let last = saved.visits.len().checked_sub(1)?;
        Some(Self { current: saved.current.min(last), visits: saved.visits })
    }

    /// The nearest places, to save them.
    pub fn save(&self) -> SavedPane {
        SavedPane::around(&self.visits, self.current)
    }

    /// The visit on screen, with the scroll and selection to restore.
    pub fn current(&self) -> &Visit {
        &self.visits[self.current]
    }

    /// Remembers how the current place looks.
    pub fn leave(&mut self, scroll: f32, selection: SavedSelection) {
        let visit = &mut self.visits[self.current];
        visit.scroll = scroll;
        visit.selection = selection;
    }

    /// Goes to a new place. What was ahead is forgotten. The same place again changes nothing.
    pub fn go(&mut self, place: Place) {
        if self.current().place != place {
            self.visits.truncate(self.current + 1);
            self.visits.push(Visit::new(place));
            self.current += 1;
        }
    }

    /// Goes one step back. False when there is none.
    pub fn back(&mut self) -> bool {
        let can = self.can_go_back();
        self.current -= usize::from(can);
        can
    }

    /// Goes one step forward. False when there is none.
    pub fn forward(&mut self) -> bool {
        let can = self.can_go_forward();
        self.current += usize::from(can);
        can
    }

    /// Goes to the folder above and selects the one we came from. A drive leads to Home.
    pub fn up(&mut self) -> bool {
        let Some(above) = above(&self.current().place) else { return false };
        let child = match &self.current().place {
            Place::Folder(folder) => folder.file_name().map(|name| name.to_string_lossy().into_owned()),
            _ => None,
        };
        self.go(above);
        self.visits[self.current].selection = SavedSelection { names: child.iter().cloned().collect(), focused: child };
        true
    }

    /// Shows `place` instead of the current one, which was deleted.
    pub fn replace(&mut self, place: Place) {
        self.visits[self.current] = Visit::new(place);
        // The same place twice in a row would make a step that seems to do nothing.
        if self.visits.get(self.current + 1).is_some_and(|next| next.place == self.current().place) {
            self.visits.remove(self.current + 1);
        }
        if self.current > 0 && self.visits[self.current - 1].place == self.current().place {
            self.visits.remove(self.current);
            self.current -= 1;
        }
    }

    /// Where Back or Forward would lead.
    pub fn beside(&self, forward: bool) -> Option<&Place> {
        let at = if forward { self.current + 1 } else { self.current.checked_sub(1)? };
        self.visits.get(at).map(|visit| &visit.place)
    }

    /// Up to `most` places before the current one, or after it, the nearest first.
    pub fn places(&self, forward: bool, most: usize) -> Vec<&Place> {
        let (before, rest) = self.visits.split_at(self.current);
        if forward {
            rest.iter().skip(1).take(most).map(|visit| &visit.place).collect()
        } else {
            before.iter().rev().take(most).map(|visit| &visit.place).collect()
        }
    }

    /// Goes several steps back or forward at once. False when there are not that many.
    pub fn jump(&mut self, forward: bool, steps: usize) -> bool {
        let to = if forward { self.current.checked_add(steps) } else { self.current.checked_sub(steps) };
        let to = to.filter(|to| steps > 0 && *to < self.visits.len());
        self.current = to.unwrap_or(self.current);
        to.is_some()
    }

    /// Whether Back does something.
    pub fn can_go_back(&self) -> bool {
        self.current > 0
    }

    /// Whether Forward does something.
    pub fn can_go_forward(&self) -> bool {
        self.current + 1 < self.visits.len()
    }

    /// Where Up would lead.
    pub fn above(&self) -> Option<Place> {
        above(&self.current().place)
    }

    /// Whether Up does something.
    pub fn can_go_up(&self) -> bool {
        self.current().place != Place::Home
    }
}

fn above_root(root: Prefix) -> Place {
    match root {
        Prefix::UNC(server, _) => Place::Folder(format!(r"\\{}", server.to_string_lossy()).into()),
        _ => Place::Home,
    }
}

fn above(place: &Place) -> Option<Place> {
    match place {
        Place::Home => None,
        Place::Tool(Tool::Import) => Some(Place::Photos),
        Place::RecycleBin | Place::Settings | Place::Photos | Place::List(_) => Some(Place::Home),
        Place::Tool(tool) => Some(tool.folder().map_or(Place::Home, |folder| Place::Folder(folder.to_owned()))),
        // A share is on a PC, and that is in the network. Above a drive there is Home.
        Place::Folder(folder) if server_name(folder).is_some() => Some(Place::Tool(Tool::Network)),
        Place::Folder(folder) => Some(match (folder.parent(), folder.components().next()) {
            (Some(parent), _) => Place::Folder(parent.to_owned()),
            (None, Some(Component::Prefix(prefix))) => above_root(prefix.kind()),
            (None, _) => Place::Home,
        }),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/navigation/history.rs"]
mod tests;
