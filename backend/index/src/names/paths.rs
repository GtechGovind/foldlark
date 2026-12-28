//! Which folders have in their path what was typed after `path:`.

use std::{
    path::Path,
    sync::{
        Arc, RwLockReadGuard,
        atomic::{AtomicU8, Ordering},
    },
};

use backend_core::search::{Words, small_letter};

use super::{Names, ROOT};
use crate::drive::Drive;

/// What is known about the paths of the folders of one drive, for all threads.
pub struct Paths {
    /// The top folder in small letters.
    root: Vec<u8>,
    known: Vec<AtomicU8>,
}

impl Paths {
    const HAS: u8 = 1;
    const HAS_NOT: u8 = 2;

    pub fn all(words: &Words, drives: &[Arc<Drive>], names: &[Option<RwLockReadGuard<Names>>]) -> Vec<Self> {
        if !words.has_paths() {
            return Vec::new();
        }
        let count = |names: &Option<RwLockReadGuard<Names>>| names.as_ref().map_or(0, |names| names.parents.len());
        drives.iter().zip(names).map(|(drive, names)| Self::new(&drive.root, count(names))).collect()
    }

    fn new(root: &Path, entries: usize) -> Self {
        let root: String = root.to_string_lossy().chars().map(small_letter).collect();
        Self { root: root.into(), known: (0..entries).map(|_| AtomicU8::new(0)).collect() }
    }

    /// Whether the path of `folder` has everything that was typed for it. `path` is only room to write in.
    pub fn has(&self, names: &Names, folder: u32, words: &Words, path: &mut Vec<u8>) -> bool {
        match self.known[folder as usize].load(Ordering::Relaxed) {
            Self::HAS => return true,
            Self::HAS_NOT => return false,
            _ => {}
        }
        // What the folder around it has, it has too.
        let has = folder != ROOT && self.has(names, names.parents[folder as usize], words, path) || {
            path.clear();
            path.extend_from_slice(&self.root);
            self.write(names, folder, path);
            words.is_in_small(path)
        };
        self.known[folder as usize].store(if has { Self::HAS } else { Self::HAS_NOT }, Ordering::Relaxed);
        has
    }

    fn write(&self, names: &Names, folder: u32, path: &mut Vec<u8>) {
        if folder == ROOT {
            return;
        }
        self.write(names, names.parents[folder as usize], path);
        if path.last() != Some(&b'\\') {
            path.push(b'\\');
        }
        path.extend_from_slice(names.block.small(folder));
    }
}

#[cfg(test)]
#[path = "../../tests/unit/names/paths.rs"]
mod tests;
