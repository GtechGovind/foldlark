//! What a file or folder is, before anything is drawn.
//!
//! A folder on screen is three plain lists that point at each other by number:
//! `items` as they arrived, `sorted` (every item, in order) and `visible` (what the
//! filter leaves of `sorted`). Both row lists hold positions in `items`, so sorting
//! and filtering never move an item, and the selection stays on the same files.

mod basket;
mod disguise;
mod export;
mod filter;
mod groups;
mod jump;
mod kinds;
mod names;
mod path_text;
mod photos;
mod removal;
mod saved;
mod selection;
mod sort;
#[cfg(test)]
#[path = "../../tests/unit/items/speed.rs"]
mod speed;

pub use basket::{Basket, Held};
pub use disguise::{Disguise, disguise};
pub use export::{Heads, ListForm, ListRow, write_items};
pub use filter::{Filter, FilterError, Filtered, Show, from_wildcards};
pub use groups::{Age, Common, Group, SizeStep, Today, calendar, day_of, first_day, fold, group_items, groups};
pub use jump::Jump;
pub use kinds::Kind;
pub use path_text::{PathStyle, path_text};
pub use photos::{Taken, day_folders, is_photo, taken_at, taken_in_name};
pub use removal::{move_rows, remove_items};
pub use saved::SavedSelection;
pub use selection::Selection;
pub use sort::{Column, SortBy, SortOrder, sort_items};

use std::{path::PathBuf, time::SystemTime};

/// One row in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The name as shown, with its ending.
    pub name: String,
    pub kind: ItemKind,
    /// Bytes. Zero for folders until their total is known.
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub hidden: bool,
    pub system: bool,
    /// The content is in the cloud only. Reading it would start a download.
    pub cloud_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ItemKind {
    Folder,
    File,
}

/// Where an item is. `PathBuf` keeps names that are not valid text.
pub type ItemPath = PathBuf;
