//! Brings changes into the rows of an open folder.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
};

use backend_core::items::{Item, ItemKind, ItemPath, SortBy, remove_items};
use backend_system::folders::Change;

use super::{InBin, folder::Folder};
use crate::sizes::FolderSizes;

impl Folder<'_> {
    /// Names may repeat here, so items are told apart by where they are now.
    pub(super) fn replace_gathered(&mut self, items: Vec<Item>, bin: Vec<InBin>) {
        let now: HashSet<&Path> = bin.iter().map(|item| item.path.as_path()).collect();
        let mut old = Arc::unwrap_or_clone(std::mem::take(&mut self.rows.bin));
        let gone: Vec<usize> = (0..old.len()).filter(|&item| !now.contains(old[item].path.as_path())).collect();
        old.retain(|item| now.contains(item.path.as_path()));
        let known: HashMap<ItemPath, usize> =
            old.iter().enumerate().map(|(at, item)| (item.path.clone(), at)).collect();
        let list = Arc::make_mut(&mut self.rows.items);
        let places = remove_items(list, &gone);
        for (item, place) in items.into_iter().zip(bin) {
            match known.get(&place.path) {
                Some(&at) => list[at] = item,
                None => {
                    list.push(item);
                    old.push(place);
                }
            }
        }
        self.rows.bin = Arc::new(old);
        self.sort();
        self.send(Some(places));
    }

    /// Each change with the position of its folder in `rows.below.folders`.
    pub(super) fn change(&mut self, changes: Vec<(u32, Change)>) {
        let mut asked = HashSet::new();
        for (folder, change) in &changes {
            match change {
                Change::Added(item) | Change::Changed(item) | Change::Replaced(item) => {
                    _ = asked.insert((*folder, item.name.as_str()));
                }
                Change::Renamed { from, to } => {
                    asked.extend([(*folder, from.as_str()), (*folder, to.name.as_str())]);
                }
                Change::Removed(name) => _ = asked.insert((*folder, name.as_str())),
            }
        }
        // Folders inside that are gone under their name, and those that are new.
        let (mut gone_folders, mut new_folders) = (HashSet::new(), Vec::new());
        let below = &self.rows.below;
        let path = |folder: u32, name: &str| below.folders.get(folder as usize).map(|folder| folder.join(name));
        let items = Arc::make_mut(&mut self.rows.items);
        let count = items.len();
        let mut found: HashMap<(u32, String), usize> = HashMap::new();
        for (position, item) in items.iter().enumerate() {
            let folder = below.at(position);
            if asked.contains(&(folder, item.name.as_str())) {
                found.insert((folder, item.name.clone()), position);
            }
        }
        let mut gone = Vec::new();
        // A file that only grows stays where it is when names give the order.
        let mut is_order_same = self.look.order.by == SortBy::Name && self.look.group.is_none();
        let mut within = Vec::new();
        let sizes = self.rows.sizes.clone();
        for (folder, change) in changes {
            is_order_same &= matches!(
                &change,
                Change::Changed(item) if found.get(&(folder, item.name.clone())).is_some_and(|at| items[*at].kind == item.kind)
            );
            let (item, position) = match change {
                Change::Removed(name) => {
                    gone_folders.extend(path(folder, &name));
                    gone.extend(found.remove(&(folder, name)));
                    continue;
                }
                Change::Added(item) | Change::Changed(item) => {
                    let position = found.get(&(folder, item.name.clone())).copied();
                    (item, position)
                }
                Change::Replaced(item) => {
                    // Whatever is inside it now belongs to another folder.
                    gone_folders.extend(path(folder, &item.name));
                    gone.extend(found.remove(&(folder, item.name.clone())));
                    (item, None)
                }
                // The row stays the same row, so it stays selected.
                Change::Renamed { from, to } => {
                    gone_folders.extend(path(folder, &from));
                    let replaced = found.get(&(folder, to.name.clone())).copied();
                    let position = found.remove(&(folder, from));
                    if position.is_some() {
                        gone.extend(replaced);
                    }
                    (to, position.or(replaced))
                }
            };
            // The index only adds up what is in the open folder itself.
            let item = if folder == 0 { with_size(item, &sizes) } else { item };
            let position = position.unwrap_or(items.len());
            found.insert((folder, item.name.clone()), position);
            if item.kind == ItemKind::Folder {
                new_folders.push((folder, item.name.clone()));
            }
            if position == items.len() {
                items.push(item);
                within.push(folder);
            } else {
                items[position] = item;
            }
        }
        self.add_within(&within);
        // Also when nothing is gone: these rows are the old ones, and not a new list.
        self.moved.get_or_insert_with(|| (0..count).map(Some).collect());
        self.remove(&gone);
        self.folders_changed(&gone_folders, &new_folders);
        if !is_order_same {
            self.sort();
        }
        self.send(None);
        self.remember();
    }

    /// Only sizes are other ones, so every item stays where it is unless they give the order.
    pub(super) fn set_sizes(&mut self, sizes: FolderSizes) {
        let below = &self.rows.below;
        for (at, item) in Arc::make_mut(&mut self.rows.items).iter_mut().enumerate() {
            // Folders inside may have the same names.
            if item.kind == ItemKind::Folder && below.at(at) == 0 {
                item.size = sizes.get(&item.name).map_or(0, |total| total.bytes);
            }
        }
        self.rows.sizes = sizes;
        if self.look.order.by == SortBy::Size {
            self.sort();
        }
        self.send(None);
    }
}

/// A folder with what it holds in all.
pub(super) fn with_size(mut item: Item, sizes: &FolderSizes) -> Item {
    if item.kind == ItemKind::Folder {
        item.size = sizes.get(&item.name).map_or(0, |total| total.bytes);
    }
    item
}

/// Changes in the open folder itself.
pub(super) fn in_top(changes: Vec<Change>) -> Vec<(u32, Change)> {
    changes.into_iter().map(|change| (0, change)).collect()
}
