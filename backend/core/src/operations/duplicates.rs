//! Files with the same content: which copy stays, and which may go. At least one always stays.

use std::{collections::HashMap, hash::Hash, time::SystemTime};

use crate::items::ItemPath;

/// One of several files with the same content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileCopy {
    pub path: ItemPath,
    pub modified: Option<SystemTime>,
}

/// All files with one content. There are at least two, and one of them always stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copies {
    /// Of each file, in bytes.
    pub size: u64,
    files: Vec<FileCopy>,
    /// For each file whether it goes.
    goes: Vec<bool>,
}

/// Which copy stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    /// Nothing goes.
    All,
    Newest,
    Oldest,
    /// The one with the fewest folders around it. Copies are often buried deeper.
    ShortestPath,
}

impl Copies {
    /// Nothing goes at first. `None` for fewer than two files.
    pub fn new(size: u64, mut files: Vec<FileCopy>) -> Option<Self> {
        files.sort_by(|one, other| one.path.cmp(&other.path));
        files.dedup_by(|one, other| one.path == other.path);
        let goes = vec![false; files.len()];
        (files.len() > 1).then_some(Self { size, files, goes })
    }

    pub fn files(&self) -> impl Iterator<Item = (&FileCopy, bool)> {
        self.files.iter().zip(self.goes.iter().copied())
    }

    /// Lets every copy go but one.
    pub fn choose(&mut self, keep: Keep) {
        let depth = |file: &FileCopy| (file.path.components().count(), file.path.as_os_str().len());
        let all = self.files.iter().enumerate();
        // A file without a date is neither the newest nor the oldest while another has one.
        let stays = match keep {
            Keep::All => return self.goes.fill(false),
            Keep::Newest => all.max_by_key(|(at, file)| (file.modified, std::cmp::Reverse(*at))),
            Keep::Oldest => all.min_by_key(|(at, file)| (file.modified.is_none(), file.modified, *at)),
            Keep::ShortestPath => all.min_by_key(|(at, file)| (depth(file), *at)),
        };
        let stays = stays.map(|(at, _)| at);
        self.goes.iter_mut().enumerate().for_each(|(at, goes)| *goes = Some(at) != stays);
    }

    /// Changes one by hand. False when it was the last one that stays, and then nothing changes.
    pub fn set(&mut self, at: usize, goes: bool) -> bool {
        let others_stay = self.goes.iter().enumerate().any(|(other, goes)| other != at && !goes);
        match self.goes.get_mut(at) {
            Some(own) if !goes || others_stay => *own = goes,
            _ => return false,
        }
        true
    }

    /// One that stays, and all that go. `None` when none goes.
    pub fn to_remove(&self) -> Option<(ItemPath, Vec<ItemPath>)> {
        let of = |wanted| self.files().filter(move |(_, goes)| *goes == wanted).map(|(file, _)| file.path.clone());
        let gone: Vec<_> = of(true).collect();
        Some((of(false).next()?, gone)).filter(|(_, gone)| !gone.is_empty())
    }

    /// Bytes that are free once those that go are gone.
    pub fn freed(&self) -> u64 {
        self.size * self.goes.iter().filter(|goes| **goes).count() as u64
    }

    /// Bytes that all copies but one take.
    pub fn wasted(&self) -> u64 {
        self.size * (self.files.len() as u64 - 1)
    }

    /// Without files that are gone. `None` when there are no copies any more.
    pub fn without(self, is_gone: impl Fn(&ItemPath) -> bool) -> Option<Self> {
        let (files, goes): (Vec<_>, Vec<_>) =
            self.files.into_iter().zip(self.goes).filter(|(file, _)| !is_gone(&file.path)).unzip();
        let mut left = Self { files, goes, ..self };
        // The one that stayed may be the one that is gone.
        if !left.goes.contains(&false) {
            left.goes.fill(false);
        }
        (left.files.len() > 1).then_some(left)
    }
}

/// Puts files with the same key together, and leaves out those that are alone.
pub fn same<T, K: Hash + Eq>(files: Vec<T>, key: impl Fn(&T) -> Option<K>) -> Vec<Vec<T>> {
    let mut groups: HashMap<K, Vec<T>> = HashMap::new();
    for file in files {
        if let Some(key) = key(&file) {
            groups.entry(key).or_default().push(file);
        }
    }
    groups.into_values().filter(|group| group.len() > 1).collect()
}

#[cfg(test)]
#[path = "../../tests/unit/operations/duplicates.rs"]
mod tests;
