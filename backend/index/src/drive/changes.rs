//! Brings the names up to date where something changed.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::OsStr,
    path::{Path, PathBuf},
};

use backend_core::search::small_letter;
use backend_system::folders::long_names;

use crate::{
    drive::follow::Worker,
    drive::list::{CLOSED, ListError, look_at},
    drive::refresh::Seen,
    drive::watch::Change,
    lock,
    names::ROOT,
    names::journal::{Note, What, is_quiet},
    names::search::now,
    read, write,
};

/// With more written files than this, listing their folder is less work than looking at each.
const FEW: usize = 16;

impl Worker<'_> {
    /// Looks at the places where something changed. The disk decides, not the order of the reports,
    /// so the index ends up right however the changes were mixed.
    pub(super) fn apply(&self, changes: Vec<Change>) {
        let mut folders = Folders::new();
        let mut written = HashSet::new();
        let mut old_name = None;
        let mut renames = Vec::new();
        for change in changes {
            match change {
                Change::Written(path) => _ = written.insert(self.long(path)),
                Change::Touched(path) => add_parent(&mut folders, &self.long(path)),
                Change::RenamedFrom(path) => {
                    add_parent(&mut folders, &path);
                    old_name = Some(path);
                }
                Change::Added(path) => {
                    let path = self.long(path);
                    add_parent(&mut folders, &path);
                    self.forget(&path);
                }
                Change::RenamedTo(path) => {
                    add_parent(&mut folders, &path);
                    match old_name.take() {
                        Some(old) if self.rename_folder(&old, &path) => {
                            renames.push((old.clone(), path.clone(), true));
                            move_below(&mut folders, &old, &path);
                            // An earlier refresh may already have seen a newer folder under the old name.
                            // Then the wrong names were moved, so the inside is compared as well.
                            folders.insert(path, true);
                        }
                        old => {
                            self.forget(&path);
                            renames.extend(old.map(|old| (old, path, false)));
                        }
                    }
                }
            }
        }
        self.look_at_written(&mut folders, written);
        self.look_again(folders);
        self.note_changes(renames, false);
    }

    /// Brings all these folders up to date.
    pub(super) fn look_again(&self, folders: Folders) {
        let mut done = HashSet::new();
        for (folder, everything) in folders {
            if self.drive.is_stopping() {
                return;
            }
            self.refresh_nearest(&folder, everything, &mut done);
        }
    }

    /// Writes what came and went to the journal. `renames` has the old and the new path, and whether the
    /// names have followed already, which only folders do. Those of files show as one gone and one new.
    pub(super) fn note_changes(&self, renames: Vec<(PathBuf, PathBuf, bool)>, unwatched: bool) {
        let mut seen = std::mem::take(&mut *lock(&self.seen));
        let when = now();
        let note = |seen: Seen, old: Option<PathBuf>| Note {
            what: seen.what,
            path: seen.path,
            old,
            is_folder: seen.is_folder,
            when,
            unwatched,
        };
        let mut notes = Vec::new();
        for (old, new, is_done) in renames {
            let place = |what, path: &Path| seen.iter().position(|seen| seen.what == what && seen.path == *path);
            let both = place(What::Deleted, &old).zip(place(What::Added, &new));
            let is_folder = match both {
                Some((gone, came)) => {
                    let is_folder = seen[came].is_folder;
                    // The later one first, so that the other keeps its place.
                    seen.remove(gone.max(came));
                    seen.remove(gone.min(came));
                    is_folder
                }
                None if is_done && !self.is_quiet(&new) => true,
                None => continue,
            };
            notes.push(note(Seen { what: What::Renamed, path: new, is_folder }, Some(old)));
        }
        notes.extend(seen.into_iter().map(|seen| note(seen, None)));
        if !notes.is_empty() {
            let mut names = write(&self.drive.names);
            names.changes += 1;
            notes.into_iter().for_each(|note| names.journal.add(note));
        }
    }

    fn is_quiet(&self, path: &Path) -> bool {
        let names = read(&self.drive.names);
        names.find(path).is_some_and(|id| id != ROOT && is_quiet(&names, id, b"", 0))
    }

    /// Most changes on a drive are programs that write to files which are there already. Looking at
    /// one file is far less work than listing its folder. Folders that need a list are added to `folders`.
    fn look_at_written(&self, folders: &mut Folders, written: HashSet<PathBuf>) {
        let mut by_folder: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
        for path in written {
            if let Some(folder) = path.parent().filter(|folder| !folders.contains_key(*folder)) {
                by_folder.entry(folder.into()).or_default().push(path);
            }
        }
        for (folder, files) in by_folder {
            if files.len() > FEW || !files.iter().all(|file| self.look_at(file)) {
                folders.entry(folder).or_default();
            }
        }
    }

    /// Brings one known entry up to date. False when it is not known or not there.
    fn look_at(&self, path: &Path) -> bool {
        let Some(entry) = look_at(&self.drive.root.join(path)) else { return false };
        let names = read(&self.drive.names);
        let known = names.find(path).filter(|id| names.block.exact(*id) == entry.name);
        let Some(id) = known.filter(|id| names.same_kind(*id, entry.flags)) else { return false };
        let same = names.is_same(id, &entry);
        drop(names);
        if !same {
            // Only this thread changes the names, so the number still means the same entry.
            write(&self.drive.names).update(id, &entry);
        }
        true
    }

    /// Refreshes `folder`, or the closest folder above it that is in the index and on the disk.
    /// A closed folder is left alone: its parent tells whether it is still closed.
    ///
    /// Of thousands of deleted folders, all may lead to the same one above. `done` has those that were
    /// refreshed a moment ago. What vanished after that is reported again.
    fn refresh_nearest(&self, folder: &Path, everything: bool, done: &mut HashSet<PathBuf>) {
        for path in folder.ancestors() {
            if path != folder && done.contains(path) {
                return;
            }
            let names = read(&self.drive.names);
            let id = names.find(path).filter(|id| names.flags[*id as usize] & CLOSED == 0);
            drop(names);
            if let Some(id) = id
                && self.refresh(id, self.drive.root.join(path), everything && path == folder) != Err(ListError::Missing)
            {
                // Its own date changes with what is inside, and Windows does not always tell: when a program that opened
                // the folder by its number closes it, the new date gets into the list above without a message.
                self.look_at(path);
                done.insert(path.into());
                return;
            }
        }
    }

    /// Another folder may now have this name, so what we know about its inside is worth nothing.
    /// The refresh of its parent finds it again and reads it completely.
    fn forget(&self, path: &Path) {
        let names = read(&self.drive.names);
        let id = names.find(path).filter(|id| *id != ROOT && names.is_folder(*id));
        drop(names);
        if let Some(id) = id {
            let mut names = write(&self.drive.names);
            let parent = names.parents[id as usize];
            names.remove(parent, &[id]);
        }
    }

    /// Renames a known folder in place, which saves reading it again. False when it is not one.
    fn rename_folder(&self, old: &Path, new: &Path) -> bool {
        let names = read(&self.drive.names);
        let Some(id) = names.find(old).filter(|id| names.is_folder(*id) && old.parent() == new.parent()) else {
            return false;
        };
        let same = names.find(new) == Some(id);
        drop(names);
        if !same {
            self.forget(new);
        }
        if let Some(name) = new.file_name() {
            write(&self.drive.names).rename_folder(id, name);
        }
        true
    }

    /// Windows may report the old short form of a name. Only those contain `~`.
    fn long(&self, path: PathBuf) -> PathBuf {
        if !path.as_os_str().as_encoded_bytes().contains(&b'~') {
            return path;
        }
        // The item itself may be gone, but its folder usually is not.
        let full = self.drive.root.join(&path);
        let long = long_names(&full)
            .or_else(|| Some(long_names(full.parent()?)?.join(full.file_name()?)))
            .and_then(|long| Some(long.strip_prefix(&self.drive.root).ok()?.to_path_buf()));
        long.unwrap_or(path)
    }
}

/// Folders to look at again, and for each whether to go into the folders it already has.
/// In order, so a folder comes before those inside it.
pub(super) type Folders = BTreeMap<PathBuf, bool>;

fn add_parent(folders: &mut Folders, path: &Path) {
    if let Some(parent) = path.parent() {
        folders.entry(parent.into()).or_default();
    }
}

/// Changes seen inside a folder before it was renamed now belong to its new name.
/// The old names stay too: they cost little, and another folder may have the old name by now.
fn move_below(folders: &mut Folders, old: &Path, new: &Path) {
    let moved: Vec<(PathBuf, bool)> =
        folders.iter().filter_map(|(folder, everything)| Some((moved(folder, old, new)?, *everything))).collect();
    for (folder, everything) in moved {
        *folders.entry(folder).or_default() |= everything;
    }
}

/// `path` with `new` in place of `old`, or `None` when it is somewhere else.
/// Windows reports the capitals that a program used, so they are not compared.
fn moved(path: &Path, old: &Path, new: &Path) -> Option<PathBuf> {
    let small = |name: &OsStr| -> String { name.to_string_lossy().chars().map(small_letter).collect() };
    let mut names = path.iter();
    old.iter().all(|name| names.next().is_some_and(|other| small(other) == small(name))).then(|| {
        let mut moved = new.to_path_buf();
        moved.extend(names);
        moved
    })
}
