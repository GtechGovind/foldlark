//! Up to four folders in a tab, beside and below each other.

use super::{History, Place, SavedPane};
use crate::{
    items::ItemPath,
    logs::{Job, events},
};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Where a pane is: at most two beside each other, and one below each of them. In the order of the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Left,
    LowerLeft,
    Right,
    LowerRight,
}

impl Side {
    fn is_right(self) -> bool {
        matches!(self, Self::Right | Self::LowerRight)
    }

    /// The place above or below.
    fn in_column(self) -> Self {
        match self {
            Self::Left => Self::LowerLeft,
            Self::LowerLeft => Self::Left,
            Self::Right => Self::LowerRight,
            Self::LowerRight => Self::Right,
        }
    }

    /// The place beside it, on the same height.
    fn in_row(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::LowerLeft => Self::LowerRight,
            Self::LowerRight => Self::LowerLeft,
        }
    }
}

/// Where each pane went: from here to there. Panes that are not in it were closed.
pub type Moves = Vec<(Side, Side)>;

/// The one to four panes of a tab. One of them is active.
#[derive(Clone, Debug)]
pub struct Panes {
    /// Never empty, and in the order of the sides. There is always one at the left, and never one below nothing.
    all: Vec<(Side, History)>,
    /// The number of the active one in `all`.
    active: usize,
    /// The one that was active before: files are copied and moved there.
    before: Option<Side>,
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
        Self { all: vec![(Side::Left, History::new(place))], active: 0, before: None }
    }

    /// The panes that were saved. `None` when there is nothing to show in them.
    pub fn restore(saved: Vec<SavedPane>, active: usize) -> Option<Self> {
        let mut all: Vec<(Side, History)> = Vec::new();
        let mut front = Side::default();
        for (at, pane) in saved.into_iter().enumerate() {
            let side = pane.side;
            let Some(history) = History::restore(pane) else { continue };
            // An older version saved no places, only one or two panes in their order.
            let mut order = [side, Side::Right, Side::LowerLeft, Side::LowerRight].into_iter();
            let Some(free) = order.find(|side| all.iter().all(|(taken, _)| taken != side)) else { break };
            all.push((free, history));
            if all.len() == 1 || at == active {
                front = free;
            }
        }
        if all.is_empty() {
            return None;
        }
        all.sort_by_key(|(side, _)| *side);
        let active = all.iter().position(|(side, _)| *side == front).unwrap_or_default();
        let mut panes = Self { all, active, before: None };
        panes.keep(|_| true);
        Some(panes)
    }

    /// The history of each pane, to save them.
    pub fn save(&self) -> Vec<SavedPane> {
        self.all.iter().map(|(side, history)| SavedPane { side: *side, ..history.save() }).collect()
    }

    /// Opens a second pane beside the first one, on the same place. When there are two beside each other
    /// already, only those of the active side stay.
    pub fn toggle_split(&mut self) -> Moves {
        let is_right = self.active_side().is_right();
        match self.has_two_columns() {
            true => self.split_or_keep(None, |side| side.is_right() == is_right),
            false => self.split_or_keep(Some(Side::Right), |_| true),
        }
    }

    /// Opens a pane below the active one, or keeps only one of the two above each other.
    pub fn toggle_split_down(&mut self) -> Moves {
        let other = self.active_side().in_column();
        match self.side(other) {
            Some(_) => self.split_or_keep(None, |side| side != other),
            None => self.split_or_keep(Some(other), |_| true),
        }
    }

    /// Closes one pane. The last one stays.
    pub fn close(&mut self, side: Side) -> Moves {
        if self.count() == 1 {
            return self.keep(|_| true);
        }
        if side == self.active_side() {
            self.activate(self.other_side());
        }
        self.split_or_keep(None, |other| other != side)
    }

    fn split_or_keep(&mut self, new: Option<Side>, keep: impl Fn(Side) -> bool) -> Moves {
        let job = Job::start(events::PANE_SPLIT);
        if let Some(new) = new {
            let (active, history) = (self.active_side(), History::new(self.active().current().place.clone()));
            self.all.push((new, history));
            self.sort(active);
        }
        let moves = self.keep(keep);
        job.done(Some(self.count() as u64));
        moves
    }

    /// Drops the other panes, and moves up and to the left what is left. The active one must stay.
    fn keep(&mut self, keep: impl Fn(Side) -> bool) -> Moves {
        let active = self.active_side();
        self.all.retain(|(side, _)| keep(*side));
        let there: Vec<Side> = self.sides().collect();
        let has = |side: Side| there.contains(&side);
        let no_left = !has(Side::Left) && !has(Side::LowerLeft);
        let new_place = |side: Side| {
            let is_alone_below = matches!(side, Side::LowerLeft | Side::LowerRight) && !has(side.in_column());
            let side = if is_alone_below { side.in_column() } else { side };
            if no_left { side.in_row() } else { side }
        };
        let moves: Moves = there.iter().map(|side| (*side, new_place(*side))).collect();
        for (side, _) in &mut self.all {
            *side = new_place(*side);
        }
        self.before = self.before.filter(|before| has(*before)).map(new_place);
        self.sort(new_place(active));
        moves
    }

    fn sort(&mut self, active: Side) {
        self.all.sort_by_key(|(side, _)| *side);
        self.active = self.all.iter().position(|(side, _)| *side == active).unwrap_or_default();
    }

    /// The places that have a pane, in the order of the keyboard.
    pub fn sides(&self) -> impl Iterator<Item = Side> {
        self.all.iter().map(|(side, _)| *side)
    }

    pub fn count(&self) -> usize {
        self.all.len()
    }

    /// Whether there is more than one pane.
    pub fn is_split(&self) -> bool {
        self.count() > 1
    }

    /// Whether there are panes beside each other.
    pub fn has_two_columns(&self) -> bool {
        self.side(Side::Right).is_some()
    }

    /// Whether another pane is above or below the active one.
    pub fn is_split_down(&self) -> bool {
        self.side(self.active_side().in_column()).is_some()
    }

    /// Which pane the keyboard and commands work on.
    pub fn active_side(&self) -> Side {
        self.all[self.active].0
    }

    /// The position of the active pane among [`Self::save`].
    pub(super) fn active_number(&self) -> usize {
        self.active
    }

    /// Makes a pane active. Nothing happens when it is not there.
    pub fn activate(&mut self, side: Side) {
        let before = self.active_side();
        let at = self.all.iter().position(|(own, _)| *own == side);
        if let Some(at) = at.filter(|at| *at != self.active) {
            (self.active, self.before) = (at, Some(before));
        }
    }

    /// Makes the next pane active, and after the last one the first.
    pub fn switch_side(&mut self) {
        self.activate(self.next_side());
    }

    /// The active pane changes places with the other one. The active folder stays active. Empty without a split.
    pub fn swap(&mut self) -> Moves {
        let (active, other) = (self.active_side(), self.other_side());
        if active == other {
            return Moves::new();
        }
        let place = |side| match side {
            side if side == active => other,
            side if side == other => active,
            side => side,
        };
        let moves = self.sides().map(|side| (side, place(side))).collect();
        for (side, _) in &mut self.all {
            *side = place(*side);
        }
        self.before = Some(active);
        self.sort(other);
        moves
    }

    /// The history of one pane, `None` when it is not there.
    pub fn side(&self, side: Side) -> Option<&History> {
        self.all.iter().find(|(own, _)| *own == side).map(|(_, history)| history)
    }

    pub fn side_mut(&mut self, side: Side) -> Option<&mut History> {
        self.all.iter_mut().find(|(own, _)| *own == side).map(|(_, history)| history)
    }

    /// The history of the active pane.
    pub fn active(&self) -> &History {
        &self.all[self.active].1
    }

    /// The history of the active pane, to move in it.
    pub fn active_mut(&mut self) -> &mut History {
        &mut self.all[self.active].1
    }

    /// The pane that files are copied and moved to: the one that was active before, or else the next one.
    pub fn other_side(&self) -> Side {
        self.before.unwrap_or_else(|| self.next_side())
    }

    fn next_side(&self) -> Side {
        self.all[(self.active + 1) % self.all.len()].0
    }

    /// Where "Copy to other pane" goes. In the same folder, the copy needs a new name.
    pub fn copy_target(&self) -> Result<&ItemPath, PaneError> {
        let other = self.side(self.other_side()).filter(|_| self.is_split()).ok_or(PaneError::NotSplit)?;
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
}

/// Windows does not look at capital letters in paths, and a typed path may differ in them.
fn same_folder(one: &Path, other: &Path) -> bool {
    one == other || one.to_string_lossy().to_lowercase() == other.to_string_lossy().to_lowercase()
}

#[cfg(test)]
#[path = "../../tests/unit/navigation/panes.rs"]
mod tests;
