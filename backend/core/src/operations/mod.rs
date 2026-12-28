//! The rules for changing files: names, conflicts, danger, and the undo journal.
//!
//! No file is touched here. Work is described as [`Step`]s, which `backend/system` carries out.

pub mod admin;
pub mod blake3;
pub mod checksums;
pub mod compare;
pub mod conflicts;
pub mod danger;
pub mod download;
pub mod duplicates;
pub mod edits;
pub mod journal;
pub mod journal_many;
#[cfg(test)]
#[path = "../../tests/unit/operations/journal.rs"]
mod journal_tests;
pub mod names;
pub(crate) mod paths;
pub mod pictures;
pub mod queue;
pub mod received;
pub mod rename_many;
pub mod rename_rules;
pub(crate) mod rows;
pub mod split;
pub mod sync;
#[cfg(test)]
#[path = "../../tests/unit/operations.rs"]
mod tests;
pub mod undo;

pub(crate) use paths::parts;
pub use paths::{is_inside, is_same};

use crate::{
    items::{ItemKind, ItemPath},
    store::StoreError,
};
use edits::Edit;
use std::{path::Path, time::SystemTime};

/// One change to the disk. Everything the app does to files is a list of these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// With `replace`, a file at `to` is overwritten for good. Used only where there is no Recycle Bin.
    Copy {
        from: ItemPath,
        to: ItemPath,
        replace: bool,
    },
    /// `replace` is as for `Copy`.
    Move {
        from: ItemPath,
        to: ItemPath,
        replace: bool,
    },
    Rename {
        from: ItemPath,
        to: ItemPath,
    },
    New {
        path: ItemPath,
        kind: ItemKind,
    },
    /// A new item at `to` that leads to the content of `from`.
    Link {
        from: ItemPath,
        to: ItemPath,
        kind: LinkKind,
    },
    /// Delete to the Recycle Bin.
    Recycle {
        path: ItemPath,
    },
    /// Give an item that our own work made next to `to`, such as an unpacked file, its place. `from` is of no use to anyone.
    Unpack {
        from: ItemPath,
        to: ItemPath,
    },
    /// Take an item out of the Recycle Bin. `bin` is the file inside the bin.
    Restore {
        bin: ItemPath,
        to: ItemPath,
    },
    /// Delete for good.
    Delete {
        path: ItemPath,
    },
    /// Change what is known about an item. All of the edits are done, or none.
    Edit {
        path: ItemPath,
        edits: Vec<Edit>,
    },
}

/// The ways one file or folder can be in two places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    /// A small file that opens the other one.
    Shortcut,
    /// Looks like the other one to every app, on any drive.
    Symbolic,
    /// The same for a folder on a drive of this PC, without special rights.
    Junction,
    /// A second name for one file. The content stays until both are deleted.
    Hard,
}

impl LinkKind {
    pub const ALL: [Self; 4] = [Self::Shortcut, Self::Symbolic, Self::Junction, Self::Hard];
}

impl Step {
    /// False for steps that are for good. Ask the user before running one.
    pub fn can_undo(&self) -> bool {
        !matches!(self, Self::Delete { .. } | Self::Copy { replace: true, .. } | Self::Move { replace: true, .. })
    }

    /// What must exist before the step.
    pub fn source(&self) -> Option<&Path> {
        match self {
            Self::Copy { from, .. }
            | Self::Move { from, .. }
            | Self::Rename { from, .. }
            | Self::Link { from, .. }
            | Self::Unpack { from, .. } => Some(from),
            Self::Recycle { path } | Self::Delete { path } | Self::Edit { path, .. } => Some(path),
            Self::Restore { bin, .. } => Some(bin),
            Self::New { .. } => None,
        }
    }

    /// What the step makes.
    pub fn target(&self) -> Option<&Path> {
        match self {
            Self::Copy { to, .. }
            | Self::Move { to, .. }
            | Self::Rename { to, .. }
            | Self::Link { to, .. }
            | Self::Restore { to, .. }
            | Self::Unpack { to, .. } => Some(to),
            Self::New { path, .. } => Some(path),
            Self::Recycle { .. } | Self::Delete { .. } | Self::Edit { .. } => None,
        }
    }
}

/// How a file or folder looked at one moment, to notice later changes.
///
/// For a folder, give the total size and the newest date of the files inside, at any depth, or no date when
/// there are none. Its own date is no use: it misses deeper changes, and changes when we take a file out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub kind: ItemKind,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// Why an operation is refused or could not be recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationError {
    EmptyName,
    /// The character that Windows does not allow.
    ForbiddenCharacter(char),
    /// Windows keeps names such as CON and NUL for devices.
    ReservedName,
    EndsWithDotOrSpace,
    NameTooLong,
    /// A new folder can only be made inside the open one.
    LeavesFolder,
    NameTaken,
    /// A folder cannot go inside itself.
    IntoItself,
    /// A step of this operation still runs, or was cut off and not looked at yet.
    NotSettled,
    Store(StoreError),
}

impl OperationError {
    /// A short fixed reason, for logs and for the frontend to turn into words.
    pub fn code(&self) -> &'static str {
        match self {
            Self::EmptyName => "empty_name",
            Self::ForbiddenCharacter(_) => "forbidden_character",
            Self::ReservedName => "reserved_name",
            Self::EndsWithDotOrSpace => "ends_with_dot_or_space",
            Self::NameTooLong => "name_too_long",
            Self::LeavesFolder => "leaves_folder",
            Self::NameTaken => "name_taken",
            Self::IntoItself => "into_itself",
            Self::NotSettled => "not_settled",
            Self::Store(error) => error.code(),
        }
    }
}

impl From<StoreError> for OperationError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// Refuses to copy or move a folder into itself or a folder below it. Call it before anything starts.
///
/// It compares text only, so give paths with links and short names already resolved.
pub fn check_target(items: &[ItemPath], folder: &Path) -> Result<(), OperationError> {
    let folder = paths::parts(folder);
    let into_itself = items.iter().any(|item| folder.starts_with(&paths::parts(item)));
    if into_itself { Err(OperationError::IntoItself) } else { Ok(()) }
}
