//! What is in one archive, as folders with items.

use std::{
    collections::HashMap,
    time::{Duration, UNIX_EPOCH},
};

use backend_core::{
    items::{Item, ItemKind},
    operations::{Stamp, names::check_name},
};
use plugin_api::archives::{Done, Entry};

use super::names::known_code;

/// The folders of an archive by their name in lower case. The top one has no name.
#[derive(Debug, Default)]
pub struct Contents {
    folders: HashMap<String, Folder>,
    pub can_change: bool,
    /// Something in it needs a password.
    pub is_locked: bool,
    /// Entries that will not be unpacked, with the reason.
    pub problems: Vec<(String, &'static str)>,
}

#[derive(Debug, Default)]
struct Folder {
    items: Vec<Item>,
    /// Where each item is, by its name in lower case.
    places: HashMap<String, usize>,
}

/// How much something in an archive holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Amount {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
}

impl Contents {
    /// What the plugin said is in an archive.
    pub fn of(entries: Vec<Entry>, done: Done) -> Result<Self, &'static str> {
        let mut contents = Self::default();
        contents.add(entries)?;
        contents.finish(done);
        Ok(contents)
    }

    pub(super) fn add(&mut self, entries: Vec<Entry>) -> Result<(), &'static str> {
        for entry in entries {
            self.is_locked |= entry.locked;
            if let Some(code) = entry.problem {
                self.problems.push((entry.name, known_code(&code)));
                continue;
            }
            // The plugin has cleaned the names. If one is bad all the same, nothing it says can be trusted.
            if entry.name.split('/').any(|part| check_name(part).is_err()) {
                return Err("plugin_broken");
            }
            let kind = if entry.folder { ItemKind::Folder } else { ItemKind::File };
            let modified = entry.modified.and_then(|seconds| {
                let distance = Duration::from_secs(seconds.unsigned_abs());
                if seconds < 0 { UNIX_EPOCH.checked_sub(distance) } else { UNIX_EPOCH.checked_add(distance) }
            });
            let (_, name) = split(&entry.name);
            let item = Item { size: entry.size.unwrap_or(0), modified, ..item(name, kind) };
            self.put(&entry.name, item);
        }
        Ok(())
    }

    pub(super) fn finish(&mut self, done: Done) {
        self.can_change = done.can_change;
        self.folders.entry(String::new()).or_default();
    }

    /// Archives need not name the folders their files are in, so those are made here.
    fn put(&mut self, name: &str, item: Item) {
        let mut missing = Vec::new();
        let mut folder = split(name).0;
        while !folder.is_empty() && !self.folders.contains_key(&key(folder)) {
            missing.push(folder);
            folder = split(folder).0;
        }
        for folder in missing.into_iter().rev() {
            self.put_one(folder, self::item(split(folder).1, ItemKind::Folder));
        }
        self.put_one(name, item);
    }

    fn put_one(&mut self, name: &str, item: Item) {
        let (folder, own) = split(name);
        if item.kind == ItemKind::Folder {
            self.folders.entry(key(name)).or_default();
        }
        let Folder { items, places } = self.folders.entry(key(folder)).or_default();
        match places.get(&key(own)) {
            // The folder came first without its date.
            Some(at) => items[*at] = item,
            None => {
                places.insert(key(own), items.len());
                items.push(item);
            }
        }
    }

    /// What is directly in `folder`, or `None` when there is no such folder.
    pub fn children(&self, folder: &str) -> Option<&[Item]> {
        self.folders.get(&key(folder)).map(|folder| folder.items.as_slice())
    }

    pub fn item(&self, name: &str) -> Option<&Item> {
        let (folder, own) = split(name);
        let folder = self.folders.get(&key(folder))?;
        folder.places.get(&key(own)).map(|at| &folder.items[*at])
    }

    pub fn is_file(&self, name: &str) -> bool {
        self.item(name).is_some_and(|item| item.kind == ItemKind::File)
    }

    pub fn stamp(&self, name: &str) -> Option<Stamp> {
        self.item(name).map(|item| Stamp { kind: item.kind, size: item.size, modified: item.modified })
    }

    /// All of `name` with everything inside. For the whole archive give an empty name.
    pub fn amount(&self, name: &str) -> Amount {
        let mut amount = Amount::default();
        let mut waiting = vec![name.to_owned()];
        if let Some(item) = self.item(name).filter(|item| item.kind == ItemKind::File) {
            return Amount { files: 1, folders: 0, bytes: item.size };
        }
        while let Some(folder) = waiting.pop() {
            for item in self.children(&folder).unwrap_or_default() {
                match item.kind {
                    ItemKind::Folder => {
                        amount.folders += 1;
                        waiting.push(inside(&folder, &item.name));
                    }
                    ItemKind::File => {
                        amount.files += 1;
                        amount.bytes = amount.bytes.saturating_add(item.size);
                    }
                }
            }
        }
        amount
    }
}

/// `name` in `folder`.
pub fn inside(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.into() } else { format!("{folder}/{name}") }
}

/// The folder, and the name in it.
pub fn split(name: &str) -> (&str, &str) {
    name.rsplit_once('/').unwrap_or(("", name))
}

fn key(name: &str) -> String {
    name.to_lowercase()
}

fn item(name: &str, kind: ItemKind) -> Item {
    Item { name: name.into(), kind, size: 0, modified: None, hidden: false, system: false, cloud_only: false }
}

#[cfg(test)]
#[path = "../../tests/unit/archives/contents.rs"]
mod tests;
