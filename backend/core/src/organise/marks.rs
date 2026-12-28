//! The items that have a tag, a collection or a note.

use std::{collections::HashMap, path::Path, sync::Arc};

use super::{List, ListId};
use crate::{
    items::{ItemKind, ItemPath},
    operations,
};

/// More than anybody writes about one file.
const LONGEST_NOTE: usize = 20_000;

/// Names one marked item for as long as it has a mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MarkId(pub i64);

/// The number that Windows gave an item. It stays the same when the item is renamed or moved on its drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Identity {
    pub volume: u64,
    pub number: [u8; 16],
}

/// One item and what the user added to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marked {
    pub id: MarkId,
    pub path: ItemPath,
    pub kind: ItemKind,
    pub identity: Option<Identity>,
    /// It was deleted, or moved by another program to where we cannot see. Its marks wait.
    pub is_gone: bool,
    pub note: String,
    pub lists: Vec<ListId>,
}

/// What one row shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub lists: Vec<ListId>,
    pub note: Arc<str>,
}

/// Everything the user added, ready to ask.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Organised {
    /// By name, tags and collections and searches together.
    pub lists: Vec<List>,
    pub marked: Vec<Marked>,
    /// By folder and then by name, both in the form we compare.
    folders: HashMap<String, HashMap<String, Marks>>,
}

/// A note is longer than [`check_note`] allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteTooLong;

/// The note as it is saved. An empty one removes it.
pub fn check_note(typed: &str) -> Result<&str, NoteTooLong> {
    let note = typed.trim();
    if note.len() > LONGEST_NOTE { Err(NoteTooLong) } else { Ok(note) }
}

/// A path in the one form we compare: Windows sees `C:\A\` and `\\?\c:\a` as the same place.
pub fn place_key(path: &Path) -> String {
    operations::path_parts(path).join("\\")
}

impl Organised {
    pub fn new(mut lists: Vec<List>, marked: Vec<Marked>) -> Self {
        lists.sort_by_cached_key(|list| list.name.to_lowercase());
        let mut folders: HashMap<String, HashMap<String, Marks>> = HashMap::new();
        for one in marked.iter().filter(|one| !one.is_gone) {
            let key = place_key(&one.path);
            let (folder, name) = key.rsplit_once('\\').unwrap_or(("", &key));
            let marks = folders.entry(folder.to_owned()).or_default().entry(name.to_owned()).or_default();
            // Two can only meet here while one of them is being looked for.
            marks.lists.extend(&one.lists);
            marks.lists.sort_by_key(|id| lists.iter().position(|list| list.id == *id));
            marks.lists.dedup();
            if marks.note.is_empty() {
                marks.note = one.note.as_str().into();
            }
        }
        Self { lists, marked, folders }
    }

    pub fn list(&self, id: ListId) -> Option<&List> {
        self.lists.iter().find(|list| list.id == id)
    }

    /// What the items directly in `folder` have, for [`Marks`] by name. `None` when no item there has anything.
    pub fn inside(&self, folder: &Path) -> Option<&HashMap<String, Marks>> {
        if self.folders.is_empty() { None } else { self.folders.get(&place_key(folder)) }
    }

    /// What one item has.
    pub fn of(&self, path: &Path) -> Option<&Marks> {
        if self.folders.is_empty() {
            return None;
        }
        let key = place_key(path);
        let (folder, name) = key.rsplit_once('\\')?;
        self.folders.get(folder)?.get(name)
    }

    /// The items of a tag or a collection that are there now.
    pub fn items_of(&self, list: ListId) -> impl Iterator<Item = &Marked> {
        self.marked.iter().filter(move |one| !one.is_gone && one.lists.contains(&list))
    }
}
