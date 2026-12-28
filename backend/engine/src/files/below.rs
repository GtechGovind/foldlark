//! Items of the folders inside the open one: of those opened in place, or of all of them at once.
//!
//! They lie in the same list as the items of the folder itself. `within` says for each one in which folder it is.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use backend_core::{
    items::{Item, ItemKind, remove_items},
    logs::{Job, events},
    navigation::{Place, is_remote},
};
use backend_system::folders::list_one_of_many;

use super::{Folder, SHOW_EVERY, read};

/// Showing the rows takes at most this part of the time of a walk.
const SHOW_SHARE: u32 = 4;

/// More items than this are not shown at once. They would only cost memory.
pub const MOST: usize = 500_000;

/// The part of the rows that tells folders apart. All of it is empty until a folder inside is shown.
#[derive(Clone, Debug, Default)]
pub struct Below {
    /// For each item, the folder it is in, as a position in `folders`. Items after the end are in the open folder.
    pub within: Arc<Vec<u32>>,
    /// Paths from the open folder. The first one is the open folder itself, and empty.
    pub folders: Arc<Vec<PathBuf>>,
    /// The folders that are open in place.
    pub open: Arc<Vec<PathBuf>>,
    /// Everything below is shown, in one list.
    pub is_flat: bool,
    /// Folders that could not be read.
    pub unread: usize,
    /// There is more than [`MOST`] items.
    pub is_cut: bool,
}

impl Below {
    /// The folder an item is in, from the open folder.
    pub fn folder(&self, item: usize) -> &Path {
        self.folders.get(self.at(item) as usize).map_or(Path::new(""), PathBuf::as_path)
    }

    /// How many folders are around an item, inside the open one.
    pub fn depth(&self, item: usize) -> usize {
        if self.is_flat { 0 } else { self.folder(item).components().count() }
    }

    pub(super) fn at(&self, item: usize) -> u32 {
        self.within.get(item).copied().unwrap_or(0)
    }
}

/// What is still to do.
#[derive(Default)]
pub struct Reading {
    /// Positions in `folders`.
    pub to_read: VecDeque<u32>,
    /// Logs one walk through everything below.
    job: Option<Job>,
    shown_at: Option<Instant>,
    /// How long showing the rows took. A long list is shown less often.
    cost: Duration,
    is_watching: bool,
}

impl Reading {
    pub fn has_more(&self) -> bool {
        !self.to_read.is_empty()
    }
}

impl Folder<'_> {
    /// Follows a new look: which folders are open in place, and whether everything below is shown.
    /// True when the rows have to be sorted again.
    pub(super) fn show_below(&mut self, open: &[PathBuf], is_flat: bool) -> bool {
        let Place::Folder(folder) = &self.place else { return false };
        let now = &self.rows.below;
        if now.is_flat == is_flat && (is_flat || now.open[..] == *open) {
            return false;
        }
        if !self.reading.is_watching {
            // Before reading, so that no change is missed.
            self.reading.is_watching = true;
            self.watch_below(&folder.clone());
        }
        if is_flat || now.is_flat {
            self.forget_below();
            self.rows.below.is_flat = is_flat;
            self.rows.below.open = Arc::default();
            self.rows.is_loading = is_flat;
            self.reading.job = is_flat.then(|| Job::start(events::VIEW_FLAT));
        }
        if is_flat {
            self.read_later(0..self.rows.items.len());
            self.finish_when_read();
            return true;
        }
        let closed: Vec<PathBuf> = self.rows.below.open.iter().filter(|old| !open.contains(old)).cloned().collect();
        self.forget(|folder| closed.iter().any(|closed| folder.starts_with(closed)));
        for folder in open {
            if !self.rows.below.open.contains(folder) && is_plain(folder) {
                Arc::make_mut(&mut self.rows.below.open).push(folder.clone());
                let at = self.number(folder);
                self.reading.to_read.push_back(at);
            }
        }
        true
    }

    /// Stops the walk. What is here stays, and later changes to it are still followed.
    pub(super) fn stop_reading(&mut self) {
        self.reading.to_read.clear();
        self.reading.job = None;
        self.rows.is_loading = false;
        self.sort();
        self.send(None);
    }

    /// Reads one more folder, and shows the rows when it is time.
    pub(super) fn read_next(&mut self) {
        let (Place::Folder(top), Some(at)) = (&self.place, self.reading.to_read.pop_front()) else { return };
        let Some(folder) = self.rows.below.folders.get(at as usize).cloned() else { return };
        let (cancel, is_flat, before) = (self.cancel, self.rows.below.is_flat, self.rows.items.len());
        // These rows are the old ones with more in between, so the list stays where the user is.
        self.moved.get_or_insert_with(|| (0..before).map(Some).collect());
        let items = Arc::make_mut(&mut self.rows.items);
        let mut add = |found: Vec<Item>| items.extend(found);
        let path = top.join(&folder);
        let listed = if self.rows.archive.is_some() || is_remote(&path) {
            read(&Place::Folder(path), None, &self.archives, cancel, &mut |found, _| add(found)).map(drop)
        } else {
            list_one_of_many(&path, !is_flat, &|| cancel.is_stopped(), &mut add).map_err(|error| error.code())
        };
        match listed {
            Ok(()) => {}
            // It went away in the meantime, so it is not open either.
            Err("not_found" | "not_a_folder") if !is_flat => self.forget(|other| *other == folder),
            Err(_) => self.rows.below.unread += 1,
        }
        let count = self.rows.items.len();
        self.number_items(before, at);
        if is_flat {
            self.read_later(before..count);
        }
        if count > MOST {
            self.rows.below.is_cut = true;
            self.reading.to_read.clear();
        }
        let rest = SHOW_EVERY.max(self.reading.cost * SHOW_SHARE);
        if self.reading.has_more() && self.reading.shown_at.is_some_and(|at| at.elapsed() < rest) {
            return;
        }
        self.finish_when_read();
        let started = Instant::now();
        self.sort();
        self.send(None);
        self.reading.cost = started.elapsed();
        self.reading.shown_at = Some(Instant::now());
    }

    fn finish_when_read(&mut self) {
        if !self.reading.has_more() {
            self.rows.is_loading = false;
            if let Some(job) = self.reading.job.take() {
                job.done(Some(self.rows.items.len() as u64));
            }
        }
    }

    /// Every folder among these items is read too, one after the other.
    fn read_later(&mut self, items: std::ops::Range<usize>) {
        for item in items {
            if self.rows.items[item].kind == ItemKind::Folder {
                let folder = self.path_below(item);
                let at = self.number(&folder);
                self.reading.to_read.push_back(at);
            }
        }
    }

    /// The path of an item from the open folder.
    fn path_below(&self, item: usize) -> PathBuf {
        self.rows.below.folder(item).join(&self.rows.items[item].name)
    }

    /// The position of a folder in the list of folders, new when it has none.
    pub(super) fn number(&mut self, folder: &Path) -> u32 {
        let folders = Arc::make_mut(&mut self.rows.below.folders);
        if folders.is_empty() {
            folders.push(PathBuf::new());
            self.numbers.insert(PathBuf::new(), 0);
        }
        *self.numbers.entry(folder.to_owned()).or_insert_with(|| {
            folders.push(folder.to_owned());
            (folders.len() - 1) as u32
        })
    }

    /// All items from `first` on, which have no folder yet, are in this one.
    fn number_items(&mut self, first: usize, folder: u32) {
        let within = Arc::make_mut(&mut self.rows.below.within);
        within.resize(first, 0);
        within.resize(self.rows.items.len(), folder);
    }

    /// The folders of items that were just added at the end.
    pub(super) fn add_within(&mut self, folders: &[u32]) {
        if !self.rows.below.within.is_empty() || folders.iter().any(|folder| *folder != 0) {
            let within = Arc::make_mut(&mut self.rows.below.within);
            within.resize(self.rows.items.len() - folders.len(), 0);
            within.extend(folders);
        }
    }

    /// Drops all items that are not in the open folder itself.
    pub(super) fn forget_below(&mut self) {
        self.reading.to_read.clear();
        self.forget(|_| true);
        (self.rows.below.unread, self.rows.below.is_cut) = (0, false);
    }

    /// Drops the items of these folders, and forgets that they are open.
    pub(super) fn forget(&mut self, is_gone: impl Fn(&Path) -> bool) {
        let below = &self.rows.below;
        let gone: Vec<bool> = below.folders.iter().map(|folder| folder != Path::new("") && is_gone(folder)).collect();
        if !gone.contains(&true) {
            return;
        }
        let items: Vec<usize> = (0..below.within.len()).filter(|&item| gone[below.at(item) as usize]).collect();
        let folders = below.folders.clone();
        self.reading.to_read.retain(|&at| !gone[at as usize]);
        self.numbers.retain(|_, at| !gone[*at as usize]);
        Arc::make_mut(&mut self.rows.below.open)
            .retain(|open| !folders.iter().zip(&gone).any(|(folder, gone)| *gone && folder == open));
        self.remove(&items);
    }

    /// Takes items out of the list. The next rows say where the others went.
    pub(super) fn remove(&mut self, gone: &[usize]) {
        if gone.is_empty() {
            return;
        }
        let places = remove_items(Arc::make_mut(&mut self.rows.items), gone);
        if !self.rows.below.within.is_empty() {
            let old = self.rows.below.within.clone();
            let mut within = vec![0; self.rows.items.len()];
            for (item, place) in places.iter().enumerate() {
                if let Some(place) = place {
                    within[*place] = old.get(item).copied().unwrap_or(0);
                }
            }
            self.rows.below.within = Arc::new(within);
        }
        self.moved = Some(match self.moved.take() {
            Some(before) => before.into_iter().map(|place| places.get(place?).copied().flatten()).collect(),
            None => places,
        });
    }

    /// Puts what is in an open folder right below that folder. Everything is sorted already.
    pub(super) fn put_below(&mut self) {
        let below = &self.rows.below;
        if below.is_flat || below.within.is_empty() {
            return;
        }
        let mut inside: HashMap<u32, Vec<usize>> = HashMap::new();
        for &item in &self.sorted {
            inside.entry(below.at(item)).or_default().push(item);
        }
        let mut waiting = inside.remove(&0).unwrap_or_default();
        waiting.reverse();
        self.sorted.clear();
        while let Some(item) = waiting.pop() {
            self.sorted.push(item);
            if self.rows.items[item].kind != ItemKind::Folder {
                continue;
            }
            let folder = below.folder(item).join(&self.rows.items[item].name);
            let items = self.numbers.get(&folder).and_then(|at| inside.remove(at)).unwrap_or_default();
            // They stay in the group of the folder.
            if let Some(&rank) = self.ranks.get(item) {
                items.iter().for_each(|&item| self.ranks[item] = rank);
            }
            waiting.extend(items.into_iter().rev());
        }
    }

    /// Nothing is shown in a folder that is hidden itself.
    pub(super) fn hide_below_hidden(&self, visible: &mut Vec<usize>) {
        let below = &self.rows.below;
        if below.is_flat || below.within.is_empty() {
            return;
        }
        let mut shown: HashSet<PathBuf> = HashSet::from([PathBuf::new()]);
        visible.retain(|&item| {
            let is_shown = shown.contains(below.folder(item));
            if is_shown && self.rows.items[item].kind == ItemKind::Folder {
                shown.insert(below.folder(item).join(&self.rows.items[item].name));
            }
            is_shown
        });
    }
}

/// Only names, so that nobody gets out of the open folder.
fn is_plain(folder: &Path) -> bool {
    let mut parts = folder.components();
    parts.next().is_some() && folder.components().all(|part| matches!(part, std::path::Component::Normal(_)))
}

#[cfg(test)]
#[path = "../../tests/unit/files/below.rs"]
mod tests;
