//! What must happen so that two folders hold the same. Nothing is done here: the user sees the plan first.
//!
//! After each run we remember how every file looked on both sides. Only so can we tell a file that is new on
//! one side from one that was deleted on the other. Without that memory nothing is ever deleted two ways.

use std::collections::{HashMap, HashSet};

use super::{
    Stamp,
    compare::{Difference, Pair, Side, is_unchanged},
    paths,
};
use crate::items::{ItemKind, ItemPath};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Way {
    /// The right side becomes like the left one.
    #[default]
    ToRight,
    /// Changes of both sides go to the other one.
    Both,
}

/// How a file looked on both sides when they were the same the last time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub path: ItemPath,
    pub left: Stamp,
    pub right: Stamp,
}

/// What happens to one name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// To this side, where nothing is yet.
    Copy(Side),
    /// The file of this side is replaced by the one of the other.
    Replace(Side),
    /// On this side.
    Delete(Side),
    /// The user must say which side is right. Until then nothing happens.
    Ask(Asks),
    /// The user wants it to stay as it is.
    Leave,
}

/// Why nobody but the user can decide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asks {
    /// Both sides changed it, or it was different before the first run.
    BothChanged,
    /// This side deleted it and the other one changed it.
    DeletedOn(Side),
    /// The file that would be replaced is newer. Only when the right side should become like the left one.
    TargetNewer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: ItemPath,
    pub left: Option<Stamp>,
    pub right: Option<Stamp>,
    /// What we found. The user may choose something else.
    pub found: Action,
    pub action: Action,
}

/// Why a sync does not even begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Nothing is on this side, but there was. Its drive is probably unplugged or another one.
    Empty(Side),
}

/// Stops before an empty side could empty the other one.
pub fn check(way: Way, pairs: &[Pair], known: &[Known]) -> Result<(), Stop> {
    let has = |side| pairs.iter().any(|pair| pair.on(side).is_some());
    for side in [Side::Left, Side::Right] {
        let was_filled = !known.is_empty() || (way == Way::ToRight && side == Side::Left);
        if !has(side) && has(side.other()) && was_filled {
            return Err(Stop::Empty(side));
        }
    }
    Ok(())
}

/// All changes, folders before what is in them. Equal files are not in the list.
pub fn plan(way: Way, pairs: Vec<Pair>, known: &[Known]) -> Vec<Change> {
    let known: HashMap<Vec<String>, &Known> = known.iter().map(|one| (paths::parts(&one.path), one)).collect();
    let mut changes = Vec::new();
    let mut mixed: Option<ItemPath> = None;
    for pair in pairs {
        if pair.difference == Difference::Same || mixed.as_ref().is_some_and(|top| paths::is_inside(&pair.path, top)) {
            continue;
        }
        let known = known.get(&paths::parts(&pair.path)).copied();
        let found = match way {
            Way::ToRight => to_right(&pair, known),
            Way::Both => both(&pair, known),
        };
        // A file here and a folder there: what is in the folder waits for the answer about its name.
        if pair.has_folder() && pair.left.is_some() && pair.right.is_some() {
            mixed = Some(pair.path.clone());
        }
        changes.push(Change { path: pair.path, left: pair.left, right: pair.right, found, action: found });
    }
    keep_needed_folders(&mut changes);
    changes
}

fn to_right(pair: &Pair, known: Option<&Known>) -> Action {
    match (pair.left, pair.right) {
        (Some(_), None) => Action::Copy(Side::Right),
        (None, _) => match (known, pair.right) {
            // Somebody worked on the copy after the original was deleted.
            (Some(known), Some(right)) if !is_unchanged(&known.right, &right) => {
                Action::Ask(Asks::DeletedOn(Side::Left))
            }
            _ => Action::Delete(Side::Right),
        },
        (Some(_), Some(right)) => {
            let was_touched = known.is_some_and(|known| !is_unchanged(&known.right, &right));
            match pair.difference {
                Difference::Newer(Side::Right) => Action::Ask(Asks::TargetNewer),
                Difference::Different | Difference::Unknown => Action::Ask(Asks::BothChanged),
                _ if was_touched => Action::Ask(Asks::BothChanged),
                _ => Action::Replace(Side::Right),
            }
        }
    }
}

fn both(pair: &Pair, known: Option<&Known>) -> Action {
    let changed = |side| match (known, pair.on(side)) {
        (Some(known), Some(now)) => {
            let before = if side == Side::Left { &known.left } else { &known.right };
            !is_unchanged(before, &now)
        }
        _ => true,
    };
    match (pair.left, pair.right) {
        (Some(_), None) => one_side(Side::Left, known.is_some(), changed(Side::Left)),
        (None, _) => one_side(Side::Right, known.is_some(), changed(Side::Right)),
        (Some(_), Some(_)) => match (changed(Side::Left), changed(Side::Right)) {
            (true, false) => Action::Replace(Side::Right),
            (false, true) => Action::Replace(Side::Left),
            _ => Action::Ask(Asks::BothChanged),
        },
    }
}

/// Only `side` has it.
fn one_side(side: Side, was_on_both: bool, was_changed: bool) -> Action {
    match (was_on_both, was_changed) {
        (false, _) => Action::Copy(side.other()),
        (true, false) => Action::Delete(side),
        (true, true) => Action::Ask(Asks::DeletedOn(side.other())),
    }
}

/// A folder must not go while something in it stays.
fn keep_needed_folders(changes: &mut [Change]) {
    let mut needed: HashSet<(Side, Vec<String>)> = HashSet::new();
    for at in (0..changes.len()).rev() {
        let parts = paths::parts(&changes[at].path);
        for side in [Side::Left, Side::Right] {
            let is_folder = changes[at].on(side).is_some_and(|stamp| stamp.kind == ItemKind::Folder);
            if is_folder && changes[at].action == Action::Delete(side) && needed.contains(&(side, parts.clone())) {
                // It comes back on the other side, for what is in it.
                let action = Action::Copy(side.other());
                (changes[at].found, changes[at].action) = (action, action);
            }
            if changes[at].on(side).is_some() && changes[at].action != Action::Delete(side) {
                for length in 1..parts.len() {
                    needed.insert((side, parts[..length].to_vec()));
                }
            }
        }
    }
}

impl Change {
    pub fn on(&self, side: Side) -> Option<Stamp> {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
        }
    }

    /// Makes `side` right for this name, whatever we found.
    pub fn follow(&mut self, side: Side) {
        self.action = match (self.on(side), self.on(side.other())) {
            (Some(_), Some(_)) => Action::Replace(side.other()),
            (Some(_), None) => Action::Copy(side.other()),
            (None, _) => Action::Delete(side.other()),
        };
    }

    /// The side that wins with the chosen action.
    pub fn follows(&self) -> Option<Side> {
        match self.action {
            Action::Copy(to) | Action::Replace(to) | Action::Delete(to) => Some(to.other()),
            Action::Ask(_) | Action::Leave => None,
        }
    }
}

/// Chooses for one line, and for the lines that cannot be without it.
pub fn choose(changes: &mut [Change], at: usize, side: Option<Side>) {
    let Some(change) = changes.get_mut(at) else { return };
    match side {
        Some(side) => change.follow(side),
        None => change.action = Action::Leave,
    }
    let (path, action) = (change.path.clone(), change.action);
    for other in changes.iter_mut().filter(|other| other.path != path) {
        let (is_inner, is_outer) = (paths::is_inside(&other.path, &path), paths::is_inside(&path, &other.path));
        match action {
            // The whole folder goes, or comes, with all in it.
            Action::Delete(_) | Action::Copy(_) if is_inner => {
                if let Some(side) = side {
                    other.follow(side);
                }
            }
            // Nothing can be put into a folder that is not made.
            Action::Leave if is_inner => other.action = Action::Leave,
            _ => {}
        }
        let outer_would_go = matches!(other.action, Action::Delete(gone) if action != Action::Delete(gone));
        let outer_is_missing =
            matches!(action, Action::Copy(to) if other.on(to).is_none() && other.action != Action::Copy(to));
        if is_outer && outer_is_missing {
            other.action = side.map_or(Action::Leave, |side| {
                other.follow(side);
                other.action
            });
        } else if is_outer && outer_would_go {
            other.action = Action::Leave;
        }
    }
}

/// How much a plan does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sum {
    pub copied: usize,
    pub replaced: usize,
    pub deleted: usize,
    /// Lines that wait for an answer.
    pub asked: usize,
    /// Bytes to copy.
    pub bytes: u64,
}

pub fn sum(changes: &[Change]) -> Sum {
    let mut sum = Sum::default();
    for change in changes {
        let size = |to: Side| change.on(to.other()).map_or(0, |stamp| stamp.size);
        match change.action {
            Action::Copy(to) => (sum.copied, sum.bytes) = (sum.copied + 1, sum.bytes + size(to)),
            Action::Replace(to) => (sum.replaced, sum.bytes) = (sum.replaced + 1, sum.bytes + size(to)),
            Action::Delete(_) => sum.deleted += 1,
            Action::Ask(_) => sum.asked += 1,
            Action::Leave => {}
        }
    }
    sum
}

#[cfg(test)]
#[path = "../../tests/unit/operations/sync.rs"]
mod tests;
