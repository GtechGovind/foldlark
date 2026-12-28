//! Compares what was chosen for the next commit with the last one.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use super::{Kind, Known};
use crate::store::{DAMAGED, Id, Index, Objects, Problem, tree_entries};

/// No real project has more folders in folders.
const DEEPEST: usize = 250;

/// Whether it is a folder, its mode and its name in the store.
type Line = (bool, u32, Id);
type Lines = HashMap<Vec<u8>, Line>;

/// The last commit, as far as one folder needs it.
pub struct Committed<'a> {
    objects: &'a Objects,
    index: &'a Index,
    /// The folder's own lines. Empty when the commit does not have it.
    lines: Lines,
}

impl<'a> Committed<'a> {
    /// `top` is the folder of the whole commit, and `path` leads from there to the folder.
    pub fn open(objects: &'a Objects, index: &'a Index, top: Option<Id>, path: &[u8]) -> Result<Self, Problem> {
        let mut lines = match top {
            Some(top) => read(objects, &top)?,
            None => HashMap::new(),
        };
        for name in path.split(|byte| *byte == b'/').filter(|name| !name.is_empty()) {
            lines = match lines.get(name) {
                Some((true, _, id)) => read(objects, id)?,
                _ => HashMap::new(),
            };
        }
        Ok(Self { objects, index, lines })
    }

    /// Whether a commit made now would change this file.
    pub fn is_file_staged(&self, name: &[u8], entry: usize) -> bool {
        let entry = &self.index.entries()[entry];
        let same =
            |(is_folder, mode, id): &Line| !is_folder && *mode == entry.mode && id.bytes() == self.index.id(entry);
        !self.lines.get(name).is_some_and(same)
    }

    /// The same for anything inside a folder of this one. `path` is its whole path.
    pub fn is_folder_staged(
        &self,
        name: &[u8],
        path: &[u8],
        below: Range<usize>,
        stopped: &dyn Fn() -> bool,
    ) -> Result<bool, Problem> {
        match self.lines.get(name) {
            Some((true, _, id)) => differs(self.objects, self.index, id, path, below, stopped),
            _ => Ok(true),
        }
    }

    /// Files of the commit that are neither chosen any more nor `here` on the disk, by small letters.
    pub fn removed(&self, known: &Known, here: &HashSet<String>) -> usize {
        let is_left = |name: &[u8]| {
            let name = String::from_utf8_lossy(name);
            known.find(&name).is_some() || here.contains(&name.to_lowercase())
        };
        self.lines.iter().filter(|(name, (is_folder, ..))| !is_folder && !is_left(name)).count()
    }
}

fn read(objects: &Objects, id: &Id) -> Result<Lines, Problem> {
    let tree = objects.read(id, b"tree")?;
    let entries = tree_entries(&tree, objects.hash());
    Ok(entries.map(|entry| (entry.name.to_vec(), (entry.is_folder, entry.mode, Id::new(entry.id)))).collect())
}

/// Whether the entries `below` the folder `path` are other ones than those of `id` in the commit.
fn differs(
    objects: &Objects,
    index: &Index,
    id: &Id,
    path: &[u8],
    below: Range<usize>,
    stopped: &dyn Fn() -> bool,
) -> Result<bool, Problem> {
    // Git notes the name of each folder in which nothing was chosen since, so most need no look inside.
    if let Some(noted) = index.folder(path) {
        return Ok(noted != id.bytes());
    }
    if stopped() {
        return Err("stopped");
    }
    // A folder in the store can name itself.
    if path.split(|byte| *byte == b'/').count() > DEEPEST {
        return Err(DAMAGED);
    }
    let lines = read(objects, id)?;
    let known = Known::inside(index, below, path.len() + 1);
    if known.len() != lines.len() {
        return Ok(true);
    }
    for (name, kind) in known.named() {
        let Some((is_folder, mode, id)) = lines.get(*name) else { return Ok(true) };
        let is_other = match kind {
            Kind::Folder(below) => {
                let path = [path, name].join(&b'/');
                !is_folder || differs(objects, index, id, &path, below.clone(), stopped)?
            }
            Kind::File(at) | Kind::Repository(at) | Kind::LeftOut(at) => {
                let entry = &index.entries()[*at];
                *mode != entry.mode || id.bytes() != index.id(entry)
            }
        };
        if is_other {
            return Ok(true);
        }
    }
    Ok(false)
}
