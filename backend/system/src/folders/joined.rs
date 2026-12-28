//! Joins many changes into one update that says how things are now.

use super::{
    FolderError,
    list::read_item,
    watch::{Change, Update},
};
use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};
use windows::Win32::Storage::FileSystem::{
    FILE_ACTION, FILE_ACTION_ADDED, FILE_ACTION_RENAMED_NEW_NAME, FILE_ACTION_RENAMED_OLD_NAME,
};

/// Every name that changed since the last update.
#[derive(Default)]
pub struct Joined {
    /// Names in the order they first changed, with whether that first change made them.
    names: Vec<(OsString, bool)>,
    /// Names that went away and came back.
    came_back: HashSet<OsString>,
    /// Where each name is in `names`.
    places: HashMap<OsString, usize>,
    /// New name to the name it had before any of these changes.
    renames: HashMap<OsString, OsString>,
    /// Windows sends a rename as two records.
    old_name: Option<OsString>,
    lost: bool,
}

impl Joined {
    pub fn add(&mut self, action: FILE_ACTION, name: OsString) {
        match action {
            FILE_ACTION_RENAMED_OLD_NAME => {
                self.touch(&name, false);
                self.old_name = Some(name);
            }
            FILE_ACTION_RENAMED_NEW_NAME => {
                self.touch(&name, true);
                if let Some(old) = self.old_name.take() {
                    let first = self.renames.remove(&old).unwrap_or(old);
                    self.renames.insert(name, first);
                }
            }
            action => self.touch(&name, action == FILE_ACTION_ADDED),
        }
    }

    /// Windows dropped some changes, so only a new list can be right.
    pub fn lost_some(&mut self) {
        self.lost = true;
    }

    fn touch(&mut self, name: &OsStr, made_now: bool) {
        if !self.places.contains_key(name) {
            self.places.insert(name.to_owned(), self.names.len());
            self.names.push((name.to_owned(), made_now));
        } else if made_now {
            self.came_back.insert(name.to_owned());
        }
    }

    /// Reads each changed item once. Returns `None` when nothing is left to show, or when `stopped`.
    pub fn into_update(self, folder: &Path, stopped: &dyn Fn() -> bool) -> Option<Update> {
        let Some(changes) = self.into_changes(folder, stopped)? else { return Some(Update::ListAgain) };
        (!changes.is_empty()).then(|| Update::Changes(changes.into_iter().map(|(_, change)| change).collect()))
    }

    /// The same for names that are paths from `folder`. Leaves out what is in `folder` itself.
    pub fn into_below(mut self, folder: &Path, stopped: &dyn Fn() -> bool) -> Option<Update> {
        self.names.retain(|(name, _)| Path::new(name).parent().is_some_and(|parent| parent != Path::new("")));
        self.places = self.names.iter().enumerate().map(|(at, (name, _))| (name.clone(), at)).collect();
        let Some(changes) = self.into_changes(folder, stopped)? else { return Some(Update::ListAgain) };
        (!changes.is_empty()).then_some(Update::Below(changes))
    }

    /// Each change with the folder it is in. `None` inside when only a new list can be right.
    fn into_changes(self, folder: &Path, stopped: &dyn Fn() -> bool) -> Option<Option<Vec<(PathBuf, Change)>>> {
        if self.lost {
            return Some(None);
        }
        let mut now = Vec::with_capacity(self.names.len());
        for (name, _) in &self.names {
            if stopped() {
                return None;
            }
            let item = match read_item(&folder.join(name)) {
                Ok(item) => Some(item),
                // Windows refuses to look inside a folder that is being deleted.
                Err(FolderError::NotFound | FolderError::AccessDenied) => None,
                // Not knowing is not the same as gone.
                Err(_) => return Some(None),
            };
            now.push(item.filter(|item| !differs_only_in_capitals(&item.name, last(name))));
        }

        let mut changes = Vec::new();
        let mut renamed = vec![false; self.names.len()];
        for to in 0..self.names.len() {
            let from = self.renames.get(&self.names[to].0).and_then(|from| self.places.get(from));
            let Some(&from) = from else { continue };
            // Programs that save safely rename the old file away and a new one in: that is not a rename.
            let was_there = !self.names[from].1;
            // Nor is it one when another file has already taken the old name.
            if was_there
                && !renamed[from]
                && now[from].is_none()
                && let Some(item) = now[to].take()
            {
                changes
                    .push((parent(&self.names[to].0), Change::Renamed { from: text(&self.names[from].0), to: item }));
                (renamed[from], renamed[to]) = (true, true);
            }
        }
        for (((name, made_now), item), renamed) in self.names.iter().zip(now).zip(renamed) {
            let change = match item {
                _ if renamed => continue,
                Some(item) if *made_now => Change::Added(item),
                // A file that got its own name back is still the same file.
                Some(item) if self.came_back.contains(name) && self.renames.get(name) != Some(name) => {
                    Change::Replaced(item)
                }
                Some(item) => Change::Changed(item),
                // Also when it was made only just now: the folder may have been listed in between.
                None => Change::Removed(text(name)),
            };
            changes.push((parent(name), change));
        }
        Some(Some(changes))
    }
}

/// The name itself, without the folders before it.
fn last(name: &OsStr) -> &OsStr {
    Path::new(name).file_name().unwrap_or(name)
}

fn parent(name: &OsStr) -> PathBuf {
    Path::new(name).parent().map(Path::to_owned).unwrap_or_default()
}

fn text(name: &OsStr) -> String {
    last(name).to_string_lossy().into_owned()
}

/// After renaming `a` to `A`, asking for `a` still finds `A`. For the list, `a` is gone.
fn differs_only_in_capitals(found: &str, asked: &OsStr) -> bool {
    let asked = asked.to_string_lossy();
    found != asked && found.to_lowercase() == asked.to_lowercase()
}
