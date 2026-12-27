//! Makes the index equal to the disk. The first scan is the same work, starting from nothing.

use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        Mutex, RwLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use rayon::{Scope, ThreadPool};

use crate::{
    drive::list::{CLOSED, Entry, FOLDER, ListError, list_folder},
    lock,
    names::Names,
    names::journal::{What, is_quiet},
    read, write,
};

/// Something that came or went, for the journal. Not what is inside a folder that came or went itself.
pub struct Seen {
    pub what: What,
    pub path: PathBuf,
    pub is_folder: bool,
}

/// A folder that must be read next.
struct Below {
    id: u32,
    name: OsString,
    /// It has just come itself.
    is_new: bool,
}

/// Reads folders and brings their entries up to date. Only one runs per drive at a time.
pub struct Refresh<'a> {
    pub names: &'a RwLock<Names>,
    /// Without one, the calling thread does everything itself.
    pub pool: Option<&'a ThreadPool>,
    /// Counts folders that Windows did not let us read.
    pub skipped: &'a AtomicUsize,
    pub stopped: &'a (dyn Fn() -> bool + Sync),
    /// Collects what came and went.
    pub seen: Option<&'a Mutex<Vec<Seen>>>,
    /// Collects the number of every file, to find those with several names.
    pub files: Option<&'a Mutex<Vec<(u64, u32)>>>,
}

impl Refresh<'_> {
    /// Refreshes the folder `id` at `path` and reads every new folder in it completely.
    /// With `everything`, folders that are already known are read again too.
    pub fn folder(&self, id: u32, path: PathBuf, everything: bool) -> Result<(), ListError> {
        let below = self.one(id, &path, everything, false)?;
        match self.pool {
            _ if below.is_empty() => {}
            Some(pool) => pool.scope(|scope| self.go_into(scope, &path, below, everything)),
            None => self.go_through(path, below, everything),
        }
        Ok(())
    }

    /// Reads the folders one after the other.
    fn go_through(&self, path: PathBuf, folders: Vec<Below>, everything: bool) {
        let mut waiting = vec![(path, folders)];
        while let Some((path, mut folders)) = waiting.pop() {
            let Some(next) = folders.pop() else { continue };
            let inside = path.join(next.name);
            waiting.push((path, folders));
            if (self.stopped)() {
                return;
            }
            if let Ok(below) = self.one(next.id, &inside, everything, next.is_new) {
                waiting.push((inside, below));
            }
        }
    }

    /// Reads the folders on all threads at once.
    fn go_into<'s>(&'s self, scope: &Scope<'s>, path: &Path, folders: Vec<Below>, everything: bool) {
        for Below { id, name, is_new } in folders {
            let path = path.join(name);
            scope.spawn(move |scope| {
                if (self.stopped)() {
                    return;
                }
                // A folder that vanished meanwhile is reported as a change. The others are counted.
                if let Ok(below) = self.one(id, &path, everything, is_new) {
                    self.go_into(scope, &path, below, everything);
                }
            });
        }
    }

    /// Brings one folder up to date and returns the folders inside it that must be read next.
    fn one(&self, id: u32, path: &Path, everything: bool, is_new: bool) -> Result<Vec<Below>, ListError> {
        let entries = match list_folder(path) {
            Ok(entries) => {
                if read(self.names).is_unread(id) {
                    write(self.names).set_unread(id, false);
                }
                entries
            }
            Err(ListError::Missing) => return Err(ListError::Missing),
            Err(error) => {
                self.skipped.fetch_add(1, Ordering::Relaxed);
                write(self.names).set_unread(id, true);
                if error == ListError::Denied {
                    // What was inside may no longer be seen, but that does not mean that it was deleted.
                    // After other errors the last known names stay.
                    self.apply(id, Vec::new(), false, true);
                }
                return Err(error);
            }
        };
        Ok(self.apply(id, entries, everything, is_new))
    }

    /// With `quiet`, nothing goes to the journal.
    fn apply(&self, folder: u32, entries: Vec<Entry>, everything: bool, quiet: bool) -> Vec<Below> {
        let enter = |entry: &Entry| entry.flags & (FOLDER | CLOSED) == FOLDER;
        let mut below = Vec::new();
        let (mut new, mut changed) = (Vec::new(), Vec::new());
        let mut files = Vec::new();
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
                        below.push(Below { id, name: entry.name.clone(), is_new: false });
                    }
                    files.push((entry.file, id));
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
        if let Some(seen) = self.seen.filter(|_| !quiet) {
            self.note(folder, &new, &gone, seen);
        }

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
                if let Some(id) = names.add(folder, &entry) {
                    files.push((entry.file, id));
                    if enter(&entry) {
                        below.push(Below { id, name: entry.name, is_new: true });
                    }
                }
            }
        }
        if let Some(all) = self.files {
            files.retain(|(file, _)| *file != 0);
            lock(all).extend(files);
        }
        below
    }
    /// Remembers what came to `folder` and what went from it, unless only programs care.
    fn note(&self, folder: u32, new: &[Entry], gone: &[u32], seen: &Mutex<Vec<Seen>>) {
        if new.is_empty() && gone.is_empty() {
            return;
        }
        let names = read(self.names);
        if is_quiet(&names, folder, b"", 0) {
            return;
        }
        let inside = names.path(folder, Path::new(""));
        let gone =
            gone.iter().filter(|id| !is_quiet(&names, folder, names.block.small(**id), names.flags[**id as usize]));
        let gone = gone.map(|id| (What::Deleted, names.block.exact(*id), names.is_folder(*id)));
        let new = new.iter().filter(|entry| !is_quiet(&names, folder, b"", entry.flags));
        let new = new.map(|entry| (What::Added, entry.name.clone(), entry.flags & FOLDER != 0));
        let found = gone.chain(new).map(|(what, name, is_folder)| Seen { what, path: inside.join(name), is_folder });
        lock(seen).extend(found);
    }
}
