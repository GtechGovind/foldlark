//! Makes the index equal to the disk. The first scan is the same work, starting from nothing.

use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        RwLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use rayon::{Scope, ThreadPool};

use crate::{
    drive::list::{CLOSED, Entry, FOLDER, ListError, list_folder},
    names::Names,
    read, write,
};

/// Reads folders and brings their entries up to date. Only one runs per drive at a time.
pub struct Refresh<'a> {
    pub names: &'a RwLock<Names>,
    /// Without one, the calling thread does everything itself.
    pub pool: Option<&'a ThreadPool>,
    /// Counts folders that Windows did not let us read.
    pub skipped: &'a AtomicUsize,
    pub stopped: &'a (dyn Fn() -> bool + Sync),
}

impl Refresh<'_> {
    /// Refreshes the folder `id` at `path` and reads every new folder in it completely.
    /// With `everything`, folders that are already known are read again too.
    pub fn folder(&self, id: u32, path: PathBuf, everything: bool) -> Result<(), ListError> {
        let below = self.one(id, &path, everything)?;
        match self.pool {
            _ if below.is_empty() => {}
            Some(pool) => pool.scope(|scope| self.go_into(scope, &path, below, everything)),
            None => self.go_through(path, below, everything),
        }
        Ok(())
    }

    /// Reads the folders one after the other.
    fn go_through(&self, path: PathBuf, folders: Vec<(u32, OsString)>, everything: bool) {
        let mut waiting = vec![(path, folders)];
        while let Some((path, mut folders)) = waiting.pop() {
            let Some((id, name)) = folders.pop() else { continue };
            let inside = path.join(name);
            waiting.push((path, folders));
            if (self.stopped)() {
                return;
            }
            if let Ok(below) = self.one(id, &inside, everything) {
                waiting.push((inside, below));
            }
        }
    }

    /// Reads the folders on all threads at once.
    fn go_into<'s>(&'s self, scope: &Scope<'s>, path: &Path, folders: Vec<(u32, OsString)>, everything: bool) {
        for (id, name) in folders {
            let path = path.join(name);
            scope.spawn(move |scope| {
                if (self.stopped)() {
                    return;
                }
                // A folder that vanished meanwhile is reported as a change. The others are counted.
                if let Ok(below) = self.one(id, &path, everything) {
                    self.go_into(scope, &path, below, everything);
                }
            });
        }
    }

    /// Brings one folder up to date and returns the folders inside it that must be read next.
    fn one(&self, id: u32, path: &Path, everything: bool) -> Result<Vec<(u32, OsString)>, ListError> {
        let entries = match list_folder(path) {
            Ok(entries) => entries,
            Err(ListError::Missing) => return Err(ListError::Missing),
            Err(error) => {
                self.skipped.fetch_add(1, Ordering::Relaxed);
                if error == ListError::Denied {
                    // What was inside may no longer be seen. After other errors the last known names stay.
                    self.apply(id, Vec::new(), false);
                }
                return Err(error);
            }
        };
        Ok(self.apply(id, entries, everything))
    }

    fn apply(&self, folder: u32, entries: Vec<Entry>, everything: bool) -> Vec<(u32, OsString)> {
        let enter = |entry: &Entry| entry.flags & (FOLDER | CLOSED) == FOLDER;
        let mut below = Vec::new();
        let (mut new, mut changed) = (Vec::new(), Vec::new());
        // Comparing needs only a read lock, so searches go on, and most folders did not change.
        let names = read(self.names);
        let mut old = HashMap::new();
        // A disk that changes while it is read may list a name twice. Only one of them stays.
        let mut gone: Vec<u32> =
            names.children(folder).filter_map(|child| old.insert(names.block.exact(child), child)).collect();
        for entry in entries {
            match old.remove(&entry.name) {
                Some(id) if names.same_kind(id, entry.flags) => {
                    let same = names.is_same(id, &entry);
                    if everything && enter(&entry) {
                        below.push((id, entry.name.clone()));
                    }
                    if !same {
                        changed.push((id, entry));
                    }
                }
                other => {
                    old.extend(other.map(|id| (entry.name.clone(), id)));
                    new.push(entry);
                }
            }
        }
        drop(names);
        gone.extend(old.into_values());
        gone.sort_unstable();

        if !(new.is_empty() && changed.is_empty() && gone.is_empty()) {
            let mut names = write(self.names);
            if !gone.is_empty() {
                names.remove(folder, &gone);
            }
            for (id, entry) in &changed {
                names.update(*id, entry);
            }
            // From the last to the first, because each new child is put in front.
            for entry in new.into_iter().rev() {
                if let Some(id) = names.add(folder, &entry)
                    && enter(&entry)
                {
                    below.push((id, entry.name));
                }
            }
        }
        below
    }
}
