//! Tags, collections and saved searches.

use serde::{Deserialize, Serialize};

use crate::{items::ItemPath, navigation::maybe_path};

/// How many colours and shapes a tag can have. The frontend knows what each number looks like.
pub const COLORS: u8 = 7;
pub const SHAPES: u8 = 5;
/// Longer names do not fit anywhere.
pub const LONGEST_NAME: usize = 60;

/// Names one list for as long as it exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ListId(pub i64);

impl ListId {
    /// Of a list that is not saved yet.
    pub const NEW: Self = Self(0);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    Tag,
    /// Holds items without moving them.
    Collection,
    /// Holds what its words find now.
    Search,
}

/// Something that gathers items of many folders and opens like one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    pub id: ListId,
    pub kind: ListKind,
    pub name: String,
    /// Only a tag shows it.
    pub look: TagLook,
    /// Only for a search.
    pub search: Option<LookFor>,
}

/// The colour and shape of a tag, both counted from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TagLook {
    pub color: u8,
    pub shape: u8,
}

/// What a saved search looks for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookFor {
    pub words: String,
    /// Only in here, at any depth. `None` looks everywhere.
    #[serde(default, with = "maybe_path")]
    pub folder: Option<ItemPath>,
}

/// What a pane lists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Listed {
    /// A tag, a collection or a saved search.
    Saved(ListId),
    /// What a search finds, without saving it.
    Found(LookFor),
}

/// Why a name cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListProblem {
    EmptyName,
    NameTooLong,
    /// Another list of the same kind has this name.
    NameTaken,
}

impl ListProblem {
    /// A short fixed reason, for logs and for the frontend to turn into words.
    pub fn code(self) -> &'static str {
        match self {
            Self::EmptyName => "empty_name",
            Self::NameTooLong => "name_too_long",
            Self::NameTaken => "name_taken",
        }
    }
}

/// Cleans a typed name, and checks it against the other lists. `own` is the list that gets the name, if it exists.
pub fn check_name(typed: &str, kind: ListKind, own: Option<ListId>, all: &[List]) -> Result<String, ListProblem> {
    let name = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(ListProblem::EmptyName);
    }
    if name.chars().count() > LONGEST_NAME {
        return Err(ListProblem::NameTooLong);
    }
    let small = name.to_lowercase();
    let is_taken = |list: &List| list.kind == kind && Some(list.id) != own && list.name.to_lowercase() == small;
    if all.iter().any(is_taken) { Err(ListProblem::NameTaken) } else { Ok(name) }
}

/// A colour and shape that no other tag has, or the one that fewest have.
pub fn next_look(all: &[List]) -> TagLook {
    let looks: Vec<TagLook> = all.iter().filter(|list| list.kind == ListKind::Tag).map(|list| list.look).collect();
    let uses = |look: TagLook| {
        let color = looks.iter().filter(|other| other.color == look.color).count();
        let both = looks.iter().filter(|other| **other == look).count();
        (both, color)
    };
    let every = (0..SHAPES).flat_map(|shape| (0..COLORS).map(move |color| TagLook { color, shape }));
    every.min_by_key(|look| uses(*look)).unwrap_or_default()
}
