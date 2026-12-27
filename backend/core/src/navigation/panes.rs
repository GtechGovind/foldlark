//! One or two folders side by side in a tab.

use super::{History, Place};
use crate::{
    items::ItemPath,
    logs::{Job, events},
};
use std::path::Path;

/// One half of a split tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    #[default]
    Left,
    Right,
}

/// The one or two panes of a tab. One of them is active.
#[derive(Clone, Debug)]
pub struct Panes {
    left: History,
    right: Option<History>,
    active: Side,
}

/// Why nothing can be sent to the other pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneError {
    NotSplit,
    /// The other pane shows Home or the Recycle Bin.
    NotAFolder,
    /// Both panes show the same folder, so moving would do nothing.
    SameFolder,
}

impl PaneError {
    /// A short fixed reason for logs and messages.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotSplit => "not_split",
            Self::NotAFolder => "not_a_folder",
            Self::SameFolder => "same_folder",
        }
    }
}

impl Panes {
    /// A single pane that shows `place`.
    pub fn new(place: Place) -> Self {
        Self { left: History::new(place), right: None, active: Side::Left }
    }

    /// Splits in two, both on the current place, or goes back to only the active pane.
    pub fn toggle_split(&mut self) {
        let job = Job::start(events::PANE_SPLIT);
        match self.right.take() {
            None => self.right = Some(History::new(self.left.current().place.clone())),
            Some(right) => {
                if self.active == Side::Right {
                    self.left = right;
                }
                self.active = Side::Left;
            }
        }
        job.done(Some(1 + u64::from(self.is_split())));
    }

    /// Whether there are two panes.
    pub fn is_split(&self) -> bool {
        self.right.is_some()
    }

    /// Which side the keyboard and commands work on.
    pub fn active_side(&self) -> Side {
        self.active
    }

    /// Makes a side active. Without a split it stays the left one.
    pub fn activate(&mut self, side: Side) {
        self.active = if self.is_split() { side } else { Side::Left };
    }

    /// Makes the other side active.
    pub fn switch_side(&mut self) {
        self.activate(self.other_side());
    }

    /// The history of one side, `None` when there is no such pane.
    pub fn side(&self, side: Side) -> Option<&History> {
        match side {
            Side::Left => Some(&self.left),
            Side::Right => self.right.as_ref(),
        }
    }

    /// The history of the active pane.
    pub fn active(&self) -> &History {
        match (self.active, &self.right) {
            (Side::Right, Some(right)) => right,
            _ => &self.left,
        }
    }

    /// The history of the active pane, to move in it.
    pub fn active_mut(&mut self) -> &mut History {
        match (self.active, &mut self.right) {
            (Side::Right, Some(right)) => right,
            _ => &mut self.left,
        }
    }

    /// Where "Copy to other pane" goes. In the same folder, the copy needs a new name.
    pub fn copy_target(&self) -> Result<&ItemPath, PaneError> {
        let other = self.right.as_ref().and(self.side(self.other_side())).ok_or(PaneError::NotSplit)?;
        match &other.current().place {
            Place::Folder(folder) => Ok(folder),
            _ => Err(PaneError::NotAFolder),
        }
    }

    /// Where "Move to other pane" goes.
    pub fn move_target(&self) -> Result<&ItemPath, PaneError> {
        let target = self.copy_target()?;
        match &self.active().current().place {
            Place::Folder(folder) if same_folder(folder, target) => Err(PaneError::SameFolder),
            _ => Ok(target),
        }
    }

    fn other_side(&self) -> Side {
        match self.active {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }
}

/// Windows does not look at capital letters in paths, and a typed path may differ in them.
fn same_folder(one: &Path, other: &Path) -> bool {
    one == other || one.to_string_lossy().to_lowercase() == other.to_string_lossy().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(path: &str) -> Place {
        Place::Folder(path.into())
    }

    #[test]
    fn splitting_shows_the_same_place_and_unsplitting_keeps_the_active_side() {
        let mut panes = Panes::new(folder(r"C:\a"));
        panes.switch_side();
        assert_eq!((panes.active_side(), panes.side(Side::Right).is_none()), (Side::Left, true));
        panes.toggle_split();
        assert!(panes.is_split());
        panes.switch_side();
        assert_eq!(panes.active().current().place, folder(r"C:\a"));
        panes.active_mut().go(folder(r"C:\b"));
        assert_eq!(panes.side(Side::Left).unwrap().current().place, folder(r"C:\a"));
        panes.toggle_split();
        assert_eq!((panes.is_split(), panes.active_side()), (false, Side::Left));
        assert_eq!(panes.active().current().place, folder(r"C:\b"));
        assert!(panes.active().can_go_back());
    }

    #[test]
    fn copy_and_move_use_the_other_side() {
        let mut panes = Panes::new(folder(r"C:\a"));
        assert_eq!(panes.copy_target(), Err(PaneError::NotSplit));
        panes.toggle_split();
        assert_eq!(panes.copy_target().unwrap(), &ItemPath::from(r"C:\a"));
        assert_eq!(panes.move_target().unwrap_err().code(), "same_folder");
        panes.active_mut().go(folder(r"c:\A"));
        assert_eq!(panes.move_target(), Err(PaneError::SameFolder));
        panes.active_mut().go(folder(r"C:\b"));
        assert_eq!(panes.move_target().unwrap(), &ItemPath::from(r"C:\a"));
        panes.switch_side();
        assert_eq!(panes.move_target().unwrap(), &ItemPath::from(r"C:\b"));
        panes.switch_side();
        panes.active_mut().go(Place::Home);
        panes.switch_side();
        assert_eq!(panes.copy_target(), Err(PaneError::NotAFolder));
    }
}
