//! What people add to their files: tags, notes, collections and saved searches.
//!
//! It is all in our own database, and the files are never touched. An item keeps what it has when it is renamed or
//! moved: the undo journal tells about our own changes, and the number Windows gave the item finds it after others.

mod list;
mod marks;
#[cfg(test)]
#[path = "../../tests/unit/organise.rs"]
mod tests;

pub use list::{
    COLORS, LONGEST_NAME, List, ListId, ListKind, ListProblem, Listed, LookFor, SHAPES, TagLook, check_name, next_look,
};
pub use marks::{Identity, MarkId, Marked, Marks, NoteTooLong, Organised, check_note, place_key};
