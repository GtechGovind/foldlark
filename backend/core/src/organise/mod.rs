//! What people add to their files, and how they keep them in order: tags, notes, collections and saved searches,
//! rules that sort the files of a folder, and workspaces.
//!
//! Tags, notes and collections are in our own database, and the files are never touched. An item keeps what it has when
//! it is renamed or moved: the undo journal tells about our own changes, and the number Windows gave the item finds it
//! after others.

mod list;
mod marks;
pub mod rules;
#[cfg(test)]
#[path = "../../tests/unit/organise.rs"]
mod tests;
mod workspaces;

pub use list::{
    COLORS, LONGEST_NAME, List, ListId, ListKind, ListProblem, Listed, LookFor, SHAPES, TagLook, check_name, next_look,
};
pub use marks::{Identity, MarkId, Marked, Marks, NoteTooLong, Organised, check_note, place_key};
pub use workspaces::{WorkspaceError, Workspaces};
