//! Rules that sort the files of a folder: a trial run first, then when asked or as files arrive.

mod arrivals;
#[cfg(test)]
#[path = "../../tests/unit/rules.rs"]
mod tests;

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};

pub use backend_core::organise::rules::{ENDING, FolderRules, MONTH, RuleProblem, SortRule, YEAR};
use backend_core::{
    items::{Item, ItemPath},
    organise::rules::{Place, Sorter, is_sortable},
};
use backend_system::{apps::clock_offset_at, folders::list_folder};

use crate::{Running, operations::Operations};

#[derive(Clone)]
pub struct Rules {
    operations: Operations,
}

/// What the rules would do now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trial {
    pub lines: Vec<TrialLine>,
    /// Files that no rule moves.
    pub stay: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrialLine {
    pub from: ItemPath,
    /// The full new path, or why the file stays although a rule fits.
    pub to: Result<ItemPath, &'static str>,
}

impl Trial {
    /// The files that can go, for `Task::Sort`.
    pub fn moves(&self) -> Vec<(ItemPath, ItemPath)> {
        self.lines.iter().filter_map(|line| Some((line.from.clone(), line.to.clone().ok()?))).collect()
    }
}

/// What happened while new files are sorted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RulesNews {
    /// So many files were moved.
    Sorted(usize),
    /// A file stays, for this reason.
    Stays(&'static str),
}

impl Rules {
    pub(crate) fn new(operations: &Operations) -> Self {
        Self { operations: operations.clone() }
    }

    /// Where the files of `folder` would go. `all` are the rules of every folder, to find circles. Nothing is moved.
    pub fn trial(&self, folder: PathBuf, all: Vec<FolderRules>) -> io::Result<Running<Result<Trial, &'static str>>> {
        let operations = self.operations.clone();
        Running::start("rules trial", move |events, cancel| {
            if let Some(code) = operations.why_not_on_disk(&folder) {
                events.send(Err(code));
                return;
            }
            let mut items = Vec::new();
            match list_folder(&folder, &|| cancel.is_stopped(), &mut |batch| items.extend(batch)) {
                Ok(Some(_)) => {
                    items.sort_by_cached_key(|item: &Item| item.name.to_lowercase());
                    events.send(Ok(trial(&folder, &items, &all)));
                }
                Ok(None) => {}
                Err(error) => _ = events.send(Err(error.code())),
            }
        })
    }

    /// Sorts files that arrive from now on, in every folder that wants it. Files that are there already stay.
    pub fn follow(&self, all: Vec<FolderRules>) -> io::Result<Running<RulesNews>> {
        let operations = self.operations.clone();
        Running::start("rules", move |events, cancel| arrivals::follow(&operations, &all, events, cancel))
    }
}

fn trial(folder: &Path, items: &[Item], all: &[FolderRules]) -> Trial {
    let names: HashSet<&str> = items.iter().map(|item| item.name.as_str()).collect();
    let known = RefCell::new(HashMap::new());
    let real = |path: &Path| known.borrow_mut().entry(path.to_owned()).or_insert_with(|| real(path)).clone();
    let sorter = Sorter::new(all, &clock_offset_at, &real);
    let mut trial = Trial::default();
    for item in items.iter().filter(|item| is_sortable(item, &|name| names.contains(name))) {
        let to = match sorter.place(folder, item) {
            Place::Here => {
                trial.stay += 1;
                continue;
            }
            // Moving it to another drive would download it.
            Place::Folder(_) if item.cloud_only => Err("cloud_only"),
            Place::Folder(to) => Ok(to.join(&item.name)),
            Place::Circle => Err("circle"),
        };
        trial.lines.push(TrialLine { from: folder.join(&item.name), to });
    }
    trial
}

/// The path without links, also when its last folders are not made yet.
fn real(path: &Path) -> PathBuf {
    for above in path.ancestors() {
        if let (Ok(real), Ok(rest)) = (fs::canonicalize(above), path.strip_prefix(above)) {
            return real.join(rest);
        }
    }
    path.to_owned()
}
