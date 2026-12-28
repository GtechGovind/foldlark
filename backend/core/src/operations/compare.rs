//! Compares what is in two folders, name by name.

use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, SystemTime},
};

use super::{Stamp, paths};
use crate::items::{ItemKind, ItemPath};

/// Some drives keep dates in steps of 2 seconds, so this much is no difference.
const DATE_STEP: Duration = Duration::from_secs(2);

/// Something inside one of the folders, at any depth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// From the compared folder on, such as `photos\one.jpg`.
    pub path: ItemPath,
    pub stamp: Stamp,
}

/// What makes two files of one name different.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    /// Only that both are there.
    Name,
    Size,
    /// Size and date.
    #[default]
    Date,
    /// Every byte. Slow, but always right.
    Content,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difference {
    Same,
    /// Only this side has it.
    Only(Side),
    /// Both have it, and this side was changed later.
    Newer(Side),
    /// Both have it, and nobody knows which one is newer.
    Different,
    /// A file could not be read, so this is not known.
    Unknown,
}

/// One name, on one side or on both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    pub path: ItemPath,
    pub left: Option<Stamp>,
    pub right: Option<Stamp>,
    pub difference: Difference,
}

impl Pair {
    pub fn on(&self, side: Side) -> Option<Stamp> {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
        }
    }

    /// Whether at least one side has a folder here.
    pub fn has_folder(&self) -> bool {
        [self.left, self.right].into_iter().flatten().any(|stamp| stamp.kind == ItemKind::Folder)
    }
}

/// Puts equal names together. Folders come before what is in them.
///
/// `same_content` is asked for files of equal size when comparing [`By::Content`]. It answers `None` when it cannot tell.
pub fn pairs(
    left: Vec<Entry>,
    right: Vec<Entry>,
    by: By,
    same_content: &mut dyn FnMut(&Path, u64) -> Option<bool>,
) -> Vec<Pair> {
    let mut all: BTreeMap<Vec<String>, Pair> = BTreeMap::new();
    for entry in left {
        let pair =
            Pair { path: entry.path, left: Some(entry.stamp), right: None, difference: Difference::Only(Side::Left) };
        all.insert(paths::parts(&pair.path), pair);
    }
    for entry in right {
        let new =
            || Pair { path: entry.path.clone(), left: None, right: None, difference: Difference::Only(Side::Right) };
        all.entry(paths::parts(&entry.path)).or_insert_with(new).right = Some(entry.stamp);
    }
    let mut pairs: Vec<Pair> = all.into_values().collect();
    for pair in &mut pairs {
        if let (Some(left), Some(right)) = (pair.left, pair.right) {
            pair.difference = compare(&left, &right, by, &mut || same_content(&pair.path, left.size));
        }
    }
    pairs
}

fn compare(left: &Stamp, right: &Stamp, by: By, same_content: &mut dyn FnMut() -> Option<bool>) -> Difference {
    match (left.kind, right.kind) {
        (ItemKind::Folder, ItemKind::Folder) => return Difference::Same,
        (ItemKind::File, ItemKind::File) => {}
        _ => return Difference::Different,
    }
    let is_same = match by {
        By::Name => true,
        By::Size => left.size == right.size,
        By::Date => is_unchanged(left, right),
        By::Content if left.size != right.size => false,
        By::Content => match same_content() {
            Some(is_same) => is_same,
            None => return Difference::Unknown,
        },
    };
    match (is_same, left.modified, right.modified) {
        (true, ..) => Difference::Same,
        (false, Some(one), Some(other)) if !is_same_date(one, other) => {
            Difference::Newer(if one > other { Side::Left } else { Side::Right })
        }
        _ => Difference::Different,
    }
}

/// Whether a file still looks as it did, or as its copy does.
pub fn is_unchanged(one: &Stamp, other: &Stamp) -> bool {
    let same_date = match (one.modified, other.modified) {
        (Some(one), Some(other)) => is_same_date(one, other),
        (one, other) => one == other,
    };
    // A folder's own date tells nothing.
    one.kind == other.kind && (one.kind == ItemKind::Folder || one.size == other.size && same_date)
}

fn is_same_date(one: SystemTime, other: SystemTime) -> bool {
    one.duration_since(other).unwrap_or_else(|earlier| earlier.duration()) <= DATE_STEP
}

/// Leaves out what is inside a folder that only one side has: the folder stands for all of it.
pub fn without_inner(pairs: Vec<Pair>) -> Vec<Pair> {
    let mut last: Option<ItemPath> = None;
    let mut left = Vec::with_capacity(pairs.len());
    for pair in pairs {
        if last.as_ref().is_some_and(|folder| paths::is_inside(&pair.path, folder)) {
            continue;
        }
        if pair.has_folder() && pair.difference != Difference::Same {
            last = Some(pair.path.clone());
        }
        left.push(pair);
    }
    left
}

#[cfg(test)]
#[path = "../../tests/unit/operations/compare.rs"]
mod tests;
