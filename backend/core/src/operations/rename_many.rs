//! Checks many new names together and puts the renames in an order that works.
//!
//! Nothing is renamed unless every name is fine. Items may take each other's names, also in a circle.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    path::Path,
};

use super::{
    OperationError, Step,
    names::{check_name, keep_both_name},
    paths::{fold, parts},
};
use crate::items::{ItemKind, ItemPath};

/// What an item should be called.
pub type NewName = (ItemPath, String);

/// The names that are in use in each folder.
#[derive(Clone, Debug, Default)]
pub struct Names {
    /// Folders by their folded path, with a number that stands for them in the other maps.
    folders: HashMap<String, usize>,
    used: Vec<HashSet<String>>,
}

/// A place on the disk: the number of a folder and a folded name.
type Place = (usize, String);

impl Names {
    /// Adds the names of everything in `folder`.
    pub fn add<'a>(&mut self, folder: &Path, names: impl IntoIterator<Item = &'a str>) {
        let folder = self.folder(folder);
        self.used[folder].extend(names.into_iter().map(key));
    }

    fn folder(&mut self, folder: &Path) -> usize {
        let next = self.used.len();
        let at = *self.folders.entry(parts(folder).join("\\")).or_insert(next);
        if at == next {
            self.used.push(HashSet::new());
        }
        at
    }

    fn has(&self, (folder, name): &Place) -> bool {
        self.used[*folder].contains(name)
    }
}

/// Windows drops dots and spaces at the end of a name.
fn key(name: &str) -> String {
    fold(name.trim_end_matches(['.', ' ']))
}

/// The items with the places they leave and take.
struct Places {
    from: Vec<Place>,
    to: Vec<Place>,
    /// Which item leaves a place.
    leaves: HashMap<Place, usize>,
}

impl Places {
    fn new(items: &[NewName], names: &mut Names) -> Self {
        let mut folders: HashMap<&Path, usize> = HashMap::new();
        let mut places = Self { from: Vec::new(), to: Vec::new(), leaves: HashMap::new() };
        for (at, (item, name)) in items.iter().enumerate() {
            let parent = item.parent().unwrap_or(Path::new(""));
            let folder = *folders.entry(parent).or_insert_with(|| names.folder(parent));
            let from = (folder, key(&item.file_name().unwrap_or_default().to_string_lossy()));
            places.leaves.entry(from.clone()).or_insert(at);
            places.from.push(from);
            places.to.push((folder, key(name)));
        }
        places
    }

    /// The item that has to go before `at` can take its new name.
    fn blocker(&self, at: usize) -> Option<usize> {
        self.leaves.get(&self.to[at]).copied().filter(|other| *other != at)
    }
}

/// Says for each item why it cannot get its new name. `None` means that it can.
///
/// `names` must know every folder the items are in, and is not changed.
pub fn check_names(items: &[NewName], names: &Names) -> Vec<Option<OperationError>> {
    let mut names = names.clone();
    let places = Places::new(items, &mut names);
    let mut wanted: HashMap<&Place, usize> = HashMap::new();
    for to in &places.to {
        *wanted.entry(to).or_default() += 1;
    }
    let check = |at: usize| {
        let (item, name) = &items[at];
        // An old name stays allowed, even when Windows would not accept it as a new one.
        if item.file_name().is_none_or(|old| old != name.as_str()) {
            check_name(name)?;
        }
        let to = &places.to[at];
        let is_free = !names.has(to) || places.leaves.contains_key(to);
        let is_alone = wanted[to] == 1 && places.leaves[&places.from[at]] == at;
        if is_free && is_alone { Ok(()) } else { Err(OperationError::NameTaken) }
    };
    (0..items.len()).map(|at| check(at).err()).collect()
}

/// The steps that rename all items, in an order in which no name is taken when it is needed.
///
/// Call it only when [`check_names`] found nothing. Items in deeper folders come first, because the path of an item
/// changes with the folders around it. A circle needs one name for a moment, such as "photo (2).jpg".
pub fn rename_steps(items: &[NewName], names: &Names) -> Vec<Step> {
    let mut names = names.clone();
    let is_new = |(item, name): &&NewName| item.file_name().is_none_or(|old| old != name.as_str());
    let items: Vec<NewName> = items.iter().filter(is_new).cloned().collect();
    let places = Places::new(&items, &mut names);
    let wanted: HashSet<&Place> = places.to.iter().collect();

    // First the items nobody waits for. What is left after them are circles.
    let blockers: Vec<Option<usize>> = (0..items.len()).map(|at| places.blocker(at)).collect();
    let mut is_awaited = vec![false; items.len()];
    blockers.iter().flatten().for_each(|at| is_awaited[*at] = true);
    let mut starts: Vec<usize> = (0..items.len()).collect();
    let depth: Vec<usize> = items.iter().map(|(item, _)| item.components().count()).collect();
    starts.sort_by_key(|at| (std::cmp::Reverse(depth[*at]), is_awaited[*at]));

    let mut is_done = vec![false; items.len()];
    let mut steps = Vec::with_capacity(items.len());
    for start in starts {
        let mut chain = Vec::new();
        let mut next = Some(start).filter(|at| !is_done[*at]);
        while let Some(at) = next.filter(|at| !is_done[*at]) {
            is_done[at] = true;
            chain.push(at);
            next = blockers[at];
        }
        let is_circle = chain.len() > 1 && next == Some(start);
        let step = |at: usize| {
            let (item, name) = &items[at];
            Step::Rename { from: item.clone(), to: item.with_file_name(name) }
        };
        if !is_circle {
            steps.extend(chain.into_iter().rev().map(step));
            continue;
        }
        let (item, name) = &items[start];
        let folder = places.to[start].0;
        let is_used = |name: &str| {
            let place = (folder, key(name));
            names.has(&place) || wanted.contains(&place)
        };
        let waiting = keep_both_name(name, ItemKind::File, &is_used);
        names.used[folder].insert(key(&waiting));
        let waiting = item.with_file_name(waiting);
        steps.push(Step::Rename { from: item.clone(), to: waiting.clone() });
        steps.extend(chain[1..].iter().rev().copied().map(step));
        steps.push(Step::Rename { from: waiting, to: item.with_file_name(name) });
    }
    steps
}

/// Divides steps from [`rename_steps`], or the ones that take them back, into parts that only make sense whole.
pub fn linked(steps: &[Step]) -> Vec<Range<usize>> {
    let mut groups: Vec<Range<usize>> = Vec::new();
    let mut seen: HashSet<Vec<String>> = HashSet::new();
    for (at, step) in steps.iter().enumerate() {
        let places: Vec<_> = [step.source(), step.target()].into_iter().flatten().map(parts).collect();
        match groups.last_mut() {
            Some(group) if places.iter().any(|place| seen.contains(place)) => group.end = at + 1,
            _ => {
                seen.clear();
                groups.push(at..at + 1);
            }
        }
        seen.extend(places);
    }
    groups
}

#[cfg(test)]
#[path = "../../tests/unit/operations/rename_many.rs"]
mod tests;
