//! Every file and folder of one drive, held in a few plain lists side by side.
//!
//! An entry is a number, and each list holds one fact about it. Folders link to their first child,
//! and children link to the next one, so a folder can be found, renamed or removed without a search.

pub(crate) mod block;
pub(crate) mod explore;
pub(crate) mod journal;
mod paths;
pub(crate) mod search;
pub(crate) mod snapshot;
pub(crate) mod space;
pub(crate) mod totals;

use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use backend_core::items::Item;

use crate::{
    drive::list::{CLOSED, CLOUD_ONLY, Entry, FOLDER, item},
    names::block::{NameBlock, push},
    names::journal::Journal,
};

/// The top folder. Its own name is empty, so no search finds it.
pub const ROOT: u32 = 0;
/// "No entry", at the end of a list of children.
pub const NONE: u32 = u32::MAX;
const REMOVED: u8 = 128;
/// A folder that Windows did not let us read, so what it holds is not known.
const UNREAD: u8 = 32;
/// A file with several names on the drive. They share a number in `links`.
const LINKED: u8 = 64;
/// What we found out ourselves. The list of a folder does not say it.
const OWN: u8 = UNREAD | LINKED;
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
    /// Entries that are names of the same file have the same number here.
    pub links: HashMap<u32, u64>,
    pub journal: Journal,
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
            links: HashMap::new(),
            journal: Journal::default(),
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
        self.flags[id as usize] = entry.flags | self.flags[id as usize] & OWN;
        if entry.flags & FOLDER == 0 {
            self.set_size(id, entry.size);
        }
        self.changes += 1;
    }

    /// True when the entry is already as `entry` says.
    pub fn is_same(&self, id: u32, entry: &Entry) -> bool {
        self.modified[id as usize] == entry.modified
            && self.flags[id as usize] & !OWN == entry.flags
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
        let entry = Entry { name: name.into(), size: 0, modified: self.modified[at], flags: self.flags[at], file: 0 };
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

    /// What a file takes on this PC. One that is only in the cloud takes nothing.
    pub fn size_here(&self, id: u32) -> u64 {
        if self.flags[id as usize] & CLOUD_ONLY != 0 { 0 } else { self.size(id) }
    }

    pub fn is_alive(&self, id: u32) -> bool {
        self.flags[id as usize] & REMOVED == 0
    }

    /// A folder whose inside is not in this list, because it is a link or only in the cloud.
    pub fn is_closed(&self, id: u32) -> bool {
        self.flags[id as usize] & CLOSED != 0
    }

    /// The entry as the rest of the app shows it.
    pub fn item(&self, id: u32) -> Item {
        item(self.block.exact(id), self.size(id), self.modified[id as usize], self.flags[id as usize])
    }

    pub fn is_folder(&self, id: u32) -> bool {
        self.flags[id as usize] & FOLDER != 0
    }

    /// A folder that is only a way to another one.
    pub fn is_link(&self, id: u32) -> bool {
        self.flags[id as usize] & (FOLDER | CLOSED | CLOUD_ONLY) == FOLDER | CLOSED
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
        copy.links = self.links.iter().map(|(id, file)| (new_id(*id), *file)).collect();
        copy.journal = self.journal.clone();
        copy.large_sizes = self.large_sizes.iter().map(|(id, size)| (new_id(*id), *size)).collect();
        copy
    }

    /// Bytes in memory. The few large sizes, links and odd names, and the journal, are left out.
    pub fn memory(&self) -> usize {
        let numbers = [&self.parents, &self.next, &self.sizes, &self.modified];
        let numbers: usize = numbers.iter().map(|list| list.capacity() * 4).sum();
        self.block.memory() + numbers + self.flags.capacity() + self.depths.capacity()
    }

    /// Remembers whether the inside of a folder could be read.
    pub fn set_unread(&mut self, folder: u32, is_unread: bool) {
        if self.is_unread(folder) != is_unread {
            self.flags[folder as usize] ^= UNREAD;
            self.changes += 1;
        }
    }

    pub fn is_unread(&self, folder: u32) -> bool {
        self.flags[folder as usize] & UNREAD != 0
    }

    /// Takes the number of every file, and keeps those that several names share.
    pub fn set_links(&mut self, mut files: Vec<(u64, u32)>) {
        files.retain(|(_, id)| self.flags[*id as usize] & (REMOVED | FOLDER) == 0);
        files.sort_unstable();
        files.dedup();
        let same = files.chunk_by(|a, b| a.0 == b.0).filter(|names| names.len() > 1).flatten();
        let links: HashMap<u32, u64> = same.map(|(file, id)| (*id, *file)).collect();
        if links != self.links {
            for id in self.links.keys() {
                self.flags[*id as usize] &= !LINKED;
            }
            for id in links.keys() {
                self.flags[*id as usize] |= LINKED;
            }
            self.links = links;
            self.changes += 1;
        }
    }

    /// Bytes. Zero for folders.
    pub fn size(&self, id: u32) -> u64 {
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
        self.links.remove(&id);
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
#[path = "../../tests/unit/names.rs"]
mod tests;
