//! Back, Forward and Up for one pane.

use std::path::Path;

use crate::{
    items::{ItemPath, SavedSelection},
    organise::ListId,
};

/// Something a pane can show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Home,
    Settings,
    RecycleBin,
    Folder(ItemPath),
    /// A tag, a collection or a saved search.
    List(ListId),
    /// A page that works on many files at once.
    Tool(Tool),
}

/// Such a page, and what it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tool {
    /// Files with the same content, in this folder and everything below it.
    Duplicates(ItemPath),
    /// Two folders beside each other.
    Compare(ItemPath, ItemPath),
    /// Two folders that should hold the same.
    Sync(ItemPath, ItemPath),
    /// Two files side by side.
    Files(ItemPath, ItemPath),
}

impl Tool {
    /// The folder it was opened from.
    pub fn folder(&self) -> &Path {
        match self {
            Self::Duplicates(folder) | Self::Compare(folder, _) | Self::Sync(folder, _) => folder,
            Self::Files(file, _) => file.parent().unwrap_or(file),
        }
    }
}

impl Place {
    /// Whether each row has a path of its own, because its items come from many folders.
    pub fn is_gathered(&self) -> bool {
        matches!(self, Self::RecycleBin | Self::List(_))
    }
}

/// A visited place and how the user left it.
#[derive(Clone, Debug, PartialEq)]
pub struct Visit {
    pub place: Place,
    /// How far down the list was, in pixels that do not depend on the screen.
    pub scroll: f32,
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

    /// Whether Back does something.
    /// Where Back or Forward would lead.
    pub fn beside(&self, forward: bool) -> Option<&Place> {
        let at = if forward { self.current + 1 } else { self.current.checked_sub(1)? };
        self.visits.get(at).map(|visit| &visit.place)
    }

    pub fn can_go_back(&self) -> bool {
        self.current > 0
    }

    /// Whether Forward does something.
    pub fn can_go_forward(&self) -> bool {
        self.current + 1 < self.visits.len()
    }

    /// Whether Up does something.
    pub fn can_go_up(&self) -> bool {
        self.current().place != Place::Home
    }
}

fn above(place: &Place) -> Option<Place> {
    match place {
        Place::Home => None,
        Place::RecycleBin | Place::Settings | Place::List(_) => Some(Place::Home),
        Place::Tool(tool) => Some(Place::Folder(tool.folder().to_owned())),
        Place::Folder(folder) => Some(folder.parent().map_or(Place::Home, |parent| Place::Folder(parent.to_owned()))),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/navigation/history.rs"]
mod tests;
