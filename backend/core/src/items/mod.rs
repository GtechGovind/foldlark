//! What a file or folder is, before anything is drawn.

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
