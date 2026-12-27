//! Back, Forward and Up for one pane.

use crate::items::{ItemPath, SavedSelection};

/// Something a pane can show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Home,
    RecycleBin,
    Folder(ItemPath),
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
        Place::RecycleBin => Some(Place::Home),
        Place::Folder(folder) => Some(folder.parent().map_or(Place::Home, |parent| Place::Folder(parent.to_owned()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(path: &str) -> Place {
        Place::Folder(path.into())
    }

    #[test]
    fn going_back_restores_scroll_and_selection() {
        let mut history = History::new(folder(r"C:\a"));
        assert!(!history.back() && !history.forward());
        let saved = SavedSelection { names: vec!["x".into(), "y".into()], focused: Some("y".into()) };
        history.leave(120.5, saved.clone());
        history.go(folder(r"C:\a\b"));
        assert_eq!((history.current().scroll, history.current().selection.names.len()), (0.0, 0));
        history.leave(7.0, SavedSelection::default());
        assert!(history.back());
        assert_eq!(history.current(), &Visit { place: folder(r"C:\a"), scroll: 120.5, selection: saved });
        assert!(history.forward());
        assert_eq!((&history.current().place, history.current().scroll), (&folder(r"C:\a\b"), 7.0));
    }

    #[test]
    fn a_new_place_forgets_what_was_ahead() {
        let mut history = History::new(folder(r"C:\a"));
        history.go(folder(r"C:\b"));
        history.back();
        history.go(folder(r"C:\a"));
        assert!(history.can_go_forward(), "the same place again is not a step");
        history.go(folder(r"C:\c"));
        assert!(!history.can_go_forward());
        history.back();
        assert_eq!(history.current().place, folder(r"C:\a"));
    }

    #[test]
    fn up_selects_the_folder_we_came_from_and_ends_at_home() {
        let mut history = History::new(folder(r"C:\a\b"));
        assert!(history.up());
        assert_eq!(history.current().place, folder(r"C:\a"));
        assert_eq!(history.current().selection, SavedSelection { names: vec!["b".into()], focused: Some("b".into()) });
        assert!(history.up() && history.up());
        assert_eq!(history.current().place, Place::Home);
        assert!(!history.can_go_up() && !history.up());
        assert!(history.back());
        assert_eq!(history.current().place, folder(r"C:\"));

        let mut share = History::new(folder(r"\\server\share\a"));
        assert!(share.up() && share.up());
        assert_eq!(share.current().place, Place::Home);
    }

    #[test]
    fn a_deleted_folder_is_replaced_without_an_empty_step() {
        let mut history = History::new(folder(r"C:\a"));
        history.leave(50.0, SavedSelection::default());
        for path in [r"C:\a\gone", r"C:\a", r"C:\z"] {
            history.go(folder(path));
        }
        history.back();
        history.back();
        history.replace(folder(r"C:\a"));
        assert_eq!((&history.current().place, history.current().scroll), (&folder(r"C:\a"), 50.0));
        assert!(!history.can_go_back());
        assert!(history.forward());
        assert_eq!(history.current().place, folder(r"C:\z"));
    }
}
