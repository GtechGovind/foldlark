//! Every file and folder of one drive, held in a few plain lists side by side.
//!
//! An entry is a number, and each list holds one fact about it. Folders link to their first child,
//! and children link to the next one, so a folder can be found, renamed or removed without a search.

use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use backend_core::items::Item;

use crate::{
    list::{CLOSED, Entry, FOLDER, item},
    name_block::{NameBlock, push},
};

/// The top folder. Its own name is empty, so no search finds it.
pub const ROOT: u32 = 0;
/// "No entry", at the end of a list of children.
pub const NONE: u32 = u32::MAX;
const REMOVED: u8 = 128;
/// Marks a file of 4 GB or more. Its size is in `large_sizes`.
const LARGE: u32 = u32::MAX;

pub struct Names {
    pub block: NameBlock,
    pub parents: Vec<u32>,
    /// The next child of the same parent, or `NONE`.
    pub next: Vec<u32>,
    /// Bytes for a file, the first child for a folder. A folder needs no size, and this saves a list.
    pub sizes: Vec<u32>,
    /// Seconds since 1970, or zero when unknown.
    pub modified: Vec<u32>,
    pub flags: Vec<u8>,
    /// How many folders each entry is inside.
    pub depths: Vec<u8>,
    pub large_sizes: HashMap<u32, u64>,
    /// Erased entries that still take up room.
    pub removed: usize,
    /// Goes up with every change, so an older search result is not reused.
    pub changes: u64,
}

impl Names {
    /// Only the top folder.
    pub fn new() -> Self {
        let mut names = Self::empty();
        names.block.push(OsStr::new(""));
        names.push_facts(NONE, NONE, 0, FOLDER, 0);
        names
    }

    pub fn empty() -> Self {
        Self {
            block: NameBlock::default(),
            parents: Vec::new(),
            next: Vec::new(),
            sizes: Vec::new(),
            modified: Vec::new(),
            flags: Vec::new(),
            depths: Vec::new(),
            large_sizes: HashMap::new(),
            removed: 0,
            changes: 0,
        }
    }

    /// Files and folders in the index, without the top folder.
    pub fn count(&self) -> usize {
        self.parents.len() - self.removed - 1
    }

    /// Adds an entry to a folder. `None` when the index is full.
    pub fn add(&mut self, parent: u32, entry: &Entry) -> Option<u32> {
        let id = self.block.push(&entry.name)?;
        let depth = self.depths[parent as usize].saturating_add(1);
        self.push_facts(parent, NONE, entry.modified, entry.flags, depth);
        if entry.flags & FOLDER == 0 {
            self.set_size(id, entry.size);
        }
        self.link(id, parent);
        self.changes += 1;
        Some(id)
    }

    /// Takes over size, date and attributes. The kind and the name must be the same.
    pub fn update(&mut self, id: u32, entry: &Entry) {
        self.modified[id as usize] = entry.modified;
        self.flags[id as usize] = entry.flags;
        if entry.flags & FOLDER == 0 {
            self.set_size(id, entry.size);
        }
        self.changes += 1;
    }

    /// True when the entry is already as `entry` says.
    pub fn is_same(&self, id: u32, entry: &Entry) -> bool {
        self.modified[id as usize] == entry.modified
            && self.flags[id as usize] == entry.flags
            && self.size(id) == entry.size
    }

    /// Removes these children of `parent` and everything inside them. `gone` must be in order.
    pub fn remove(&mut self, parent: u32, gone: &[u32]) {
        let kept: Vec<u32> = self.children(parent).filter(|child| gone.binary_search(child).is_err()).collect();
        self.sizes[parent as usize] = NONE;
        for child in kept.into_iter().rev() {
            self.link(child, parent);
        }
        let mut waiting = gone.to_vec();
        while let Some(id) = waiting.pop() {
            if self.is_folder(id) {
                waiting.extend(self.children(id));
            }
            self.erase(id);
        }
    }

    /// Gives a folder a new name in the same parent. Everything inside it stays.
    pub fn rename_folder(&mut self, id: u32, name: &OsStr) {
        let at = id as usize;
        let parent = self.parents[at];
        let entry = Entry { name: name.into(), size: 0, modified: self.modified[at], flags: self.flags[at] };
        let Some(new) = self.add(parent, &entry) else { return };
        let children: Vec<u32> = self.children(id).collect();
        self.sizes[new as usize] = self.sizes[at];
        for child in children {
            self.parents[child as usize] = new;
        }
        self.sizes[at] = NONE;
        self.remove(parent, &[id]);
    }

    /// The entries directly inside a folder.
    pub fn children(&self, folder: u32) -> impl Iterator<Item = u32> + '_ {
        let some = |id: u32| (id != NONE).then_some(id);
        std::iter::successors(some(self.sizes[folder as usize]), move |id| some(self.next[*id as usize]))
    }

    /// The entry at `path`, which starts below the top folder.
    pub fn find(&self, path: &Path) -> Option<u32> {
        let mut small = NameBlock::default();
        path.iter().try_fold(ROOT, |folder, name| {
            let wanted = small.push(name)?;
            let wanted = small.small(wanted);
            if !self.is_folder(folder) {
                return None;
            }
            // Capitals differ only in the rare folder that has both "a" and "A".
            self.children(folder)
                .filter(|child| self.block.small(*child) == wanted)
                .min_by_key(|child| self.block.exact(*child) != name)
        })
    }

    /// The path of an entry below `root`.
    pub fn path(&self, id: u32, root: &Path) -> PathBuf {
        let mut names: Vec<OsString> = Vec::new();
        let mut at = id;
        while at != ROOT {
            names.push(self.block.exact(at));
            at = self.parents[at as usize];
        }
        let mut path = root.to_path_buf();
        path.extend(names.iter().rev());
        path
    }

    /// The entry as the rest of the app shows it.
    pub fn item(&self, id: u32) -> Item {
        item(self.block.exact(id), self.size(id), self.modified[id as usize], self.flags[id as usize])
    }

    pub fn is_folder(&self, id: u32) -> bool {
        self.flags[id as usize] & FOLDER != 0
    }

    /// The same kind of thing: a file, a folder, or a folder we do not go into.
    pub fn same_kind(&self, id: u32, flags: u8) -> bool {
        (self.flags[id as usize] ^ flags) & (FOLDER | CLOSED) == 0
    }

    /// A copy without the erased entries.
    pub fn compact(&self) -> Self {
        let alive = |id: &u32| self.flags[*id as usize] & REMOVED == 0;
        let ids: Vec<u32> = (0..self.parents.len() as u32).filter(alive).collect();
        let mut moved = vec![NONE; self.parents.len()];
        for (new, old) in ids.iter().enumerate() {
            moved[*old as usize] = new as u32;
        }
        let new_id = |old: u32| moved.get(old as usize).copied().unwrap_or(NONE);
        let mut copy = Self { changes: self.changes + 1, ..Self::empty() };
        for id in ids {
            let at = id as usize;
            copy.block.push_from(&self.block, id);
            copy.push_facts(
                new_id(self.parents[at]),
                new_id(self.next[at]),
                self.modified[at],
                self.flags[at],
                self.depths[at],
            );
            copy.sizes[new_id(id) as usize] = if self.is_folder(id) { new_id(self.sizes[at]) } else { self.sizes[at] };
        }
        copy.large_sizes = self.large_sizes.iter().map(|(id, size)| (new_id(*id), *size)).collect();
        copy
    }

    fn size(&self, id: u32) -> u64 {
        match self.sizes[id as usize] {
            _ if self.is_folder(id) => 0,
            LARGE => self.large_sizes.get(&id).copied().unwrap_or(LARGE.into()),
            size => size.into(),
        }
    }

    fn set_size(&mut self, id: u32, size: u64) {
        self.large_sizes.remove(&id);
        self.sizes[id as usize] = u32::try_from(size).unwrap_or(LARGE);
        if size >= LARGE.into() {
            self.large_sizes.insert(id, size);
        }
    }

    fn link(&mut self, id: u32, parent: u32) {
        self.next[id as usize] = self.sizes[parent as usize];
        self.sizes[parent as usize] = id;
    }

    fn erase(&mut self, id: u32) {
        self.block.erase(id);
        self.large_sizes.remove(&id);
        self.flags[id as usize] = REMOVED;
        self.removed += 1;
        self.changes += 1;
    }

    fn push_facts(&mut self, parent: u32, next: u32, modified: u32, flags: u8, depth: u8) {
        push(&mut self.parents, parent);
        push(&mut self.next, next);
        push(&mut self.sizes, NONE);
        push(&mut self.modified, modified);
        push(&mut self.flags, flags);
        push(&mut self.depths, depth);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, size: u64, flags: u8) -> Entry {
        Entry { name: name.into(), size, modified: 7, flags }
    }

    fn all(names: &Names, folder: u32) -> Vec<(PathBuf, Item)> {
        let mut found = Vec::new();
        for id in names.children(folder) {
            found.push((names.path(id, Path::new("R:\\")), names.item(id)));
            if names.is_folder(id) {
                found.extend(all(names, id));
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found
    }

    #[test]
    fn a_folder_can_be_renamed_removed_and_packed_with_everything_inside() {
        let mut names = Names::new();
        let docs = names.add(ROOT, &entry("Docs", 0, FOLDER)).unwrap();
        let old = names.add(ROOT, &entry("Old", 0, FOLDER)).unwrap();
        let deep = names.add(docs, &entry("Deep", 0, FOLDER)).unwrap();
        names.add(deep, &entry("Big.iso", 5_000_000_000, 0)).unwrap();
        names.add(old, &entry("gone.txt", 3, 0)).unwrap();
        assert_eq!(names.find(Path::new("docs\\DEEP\\big.iso")), Some(4));

        names.rename_folder(docs, OsStr::new("Papers"));
        assert_eq!(names.find(Path::new("Docs")), None);
        names.remove(ROOT, &[old]);
        assert_eq!((names.count(), names.removed), (3, 3));

        let packed = names.compact();
        assert_eq!((packed.count(), packed.removed), (3, 0));
        assert_eq!(all(&packed, ROOT), all(&names, ROOT));
        let big = packed.find(Path::new("Papers\\Deep\\Big.iso")).unwrap();
        assert_eq!(packed.path(big, Path::new("R:\\")), Path::new("R:\\Papers\\Deep\\Big.iso"));
        assert_eq!(packed.item(big).size, 5_000_000_000);
        assert_eq!(packed.depths[big as usize], 3);
    }

    #[test]
    fn a_file_is_not_searched_for_children() {
        let mut names = Names::new();
        names.add(ROOT, &entry("a", 0, 0)).unwrap();
        assert_eq!(names.find(Path::new("a\\b")), None);
    }
}
