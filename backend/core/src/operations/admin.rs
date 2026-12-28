//! One job that needs admin rights, as the app describes it to `plugins/admin-helper`.
//!
//! The list of jobs is fixed. There is no job that runs a command or a program.

use std::{path::Path, time::SystemTime};

use serde::{Deserialize, Serialize};

use super::{danger::ProtectedPlaces, paths};
use crate::items::ItemPath;

/// More items than this are refused. The helper keeps each one open while it works.
pub const MOST_ITEMS: usize = 10_000;

/// Names in the top folder of a drive that Windows needs to start and to work.
const AT_THE_TOP: [&str; 11] = [
    "$Recycle.Bin",
    "$WinREAgent",
    "Boot",
    "bootmgr",
    "BOOTNXT",
    "EFI",
    "hiberfil.sys",
    "pagefile.sys",
    "Recovery",
    "swapfile.sys",
    "System Volume Information",
];

/// How an item looked when the user was asked. The helper compares it again before it does anything.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    /// Without links or short names in it, such as `C:\Tools\list.txt`.
    pub path: ItemPath,
    /// The number of the drive and of the item on it. Another item in the same place has another one.
    pub id: [u64; 3],
    pub is_folder: bool,
    /// Bytes. Zero for a folder.
    pub size: u64,
    /// When it was written to last, as Windows counts it. Zero for a folder.
    pub changed: u64,
    /// For a folder, `None` when the user may not look at all of it.
    pub inside: Option<Inside>,
}

/// Everything in a folder, at any depth, added up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inside {
    pub items: u64,
    pub bytes: u64,
    /// The newest date of a file.
    pub newest: u64,
    /// Links to elsewhere, which are never followed.
    pub links: u64,
}

/// One item to copy or move.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Carry {
    pub from: Seen,
    pub into: Seen,
    pub name: String,
    /// The file there now, when the user agreed to lose it.
    pub replaces: Option<Seen>,
}

/// All that can be done with admin rights.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdminWork {
    Copy(Vec<Carry>),
    /// Also gives new names.
    Move(Vec<Carry>),
    /// For good.
    Delete(Vec<Seen>),
    New {
        into: Seen,
        name: String,
        is_folder: bool,
    },
    /// Makes the user the owner of an item and everything in it, and writes down how it was.
    TakeOwnership(Seen),
    /// Puts back what the note with this number says.
    GiveBack(u64),
}

/// How the rights were before the user took ownership. Only an administrator can write it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RightsNote {
    pub path: ItemPath,
    /// The user who took ownership, as Windows writes an id.
    pub user: String,
    pub when: SystemTime,
    /// Each different set of rights once, as Windows writes it.
    pub rights: Vec<String>,
    pub items: Vec<NotedItem>,
}

/// One item of a [`RightsNote`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotedItem {
    /// The names below the item itself, which has none.
    pub below: Vec<String>,
    pub id: [u64; 3],
    /// Which of the rights it had.
    pub rights: usize,
}

/// Whether `path` is a drive, or a folder that Windows needs or that holds one. It must stay where it is.
/// `path` must be the real one.
pub fn must_stay(path: &Path, places: &ProtectedPlaces) -> bool {
    let item = paths::parts(path);
    let all = places.system.iter().chain(&places.programs).chain(&places.user);
    item.len() < 2
        || item.len() == 2 && is_at_the_top(&item)
        || all.map(|place| paths::parts(place)).any(|place| place.starts_with(&item))
}

/// Whether the rights of `path` belong to Windows: they must stay as they are, also of everything in its folders.
pub fn belongs_to_windows(path: &Path, places: &ProtectedPlaces) -> bool {
    let item = paths::parts(path);
    let inside = |place: &ItemPath| item.starts_with(&paths::parts(place));
    must_stay(path, places) || is_at_the_top(&item) || places.system.iter().chain(&places.programs).any(inside)
}

fn is_at_the_top(item: &[String]) -> bool {
    item.get(1).is_some_and(|name| AT_THE_TOP.iter().any(|known| paths::fold(known) == *name))
}

#[cfg(test)]
#[path = "../../tests/unit/operations/admin.rs"]
mod tests;
