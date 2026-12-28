//! Rules that say where the files of a folder belong. The first rule that fits a file decides.

use std::{
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};

use crate::{
    items::{Filter, Item, ItemKind, calendar, day_of},
    operations::{names::check_name, parts},
};

/// The year and month of the last change, and the ending of the name without its dot.
pub const YEAR: &str = "{year}";
pub const MONTH: &str = "{month}";
pub const ENDING: &str = "{ending}";

/// Endings of files that another program is still writing.
const UNFINISHED: [&str; 7] = [".crdownload", ".part", ".partial", ".download", ".opdownload", ".tmp", ".!ut"];

/// The rules of one folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderRules {
    pub folder: PathBuf,
    /// Sort new files when they arrive, and not only when asked.
    pub as_they_arrive: bool,
    pub rules: Vec<SortRule>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SortRule {
    /// Words, a pattern such as `*.pdf`, or a regex, like in the filter bar.
    pub names: String,
    /// A full path, or folders below the one with the rules. May hold [`YEAR`], [`MONTH`] and [`ENDING`].
    pub to: String,
}

/// Why a rule cannot be used yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleProblem {
    NoNames,
    BadRegex,
    NoTarget,
    /// Windows allows no such folder.
    BadTarget,
}

impl SortRule {
    pub fn problem(&self) -> Option<RuleProblem> {
        if self.names.trim().is_empty() {
            return Some(RuleProblem::NoNames);
        }
        if Filter::new(&self.names).is_err() {
            return Some(RuleProblem::BadRegex);
        }
        if self.to.trim().is_empty() {
            return Some(RuleProblem::NoTarget);
        }
        let example = self.to.replace(YEAR, "2000").replace(MONTH, "01").replace(ENDING, "txt");
        path(&example).is_none().then_some(RuleProblem::BadTarget)
    }

    /// The folder for `item`. `None` when the item has nothing to put in for a mark.
    fn target(&self, folder: &Path, item: &Item, clock: &dyn Fn(SystemTime) -> i64) -> Option<PathBuf> {
        let mut to = self.to.clone();
        if to.contains(YEAR) || to.contains(MONTH) {
            let changed = item.modified?;
            let (year, month, _) = calendar(day_of(changed, clock(changed)));
            to = to.replace(YEAR, &format!("{year:04}")).replace(MONTH, &format!("{month:02}"));
        }
        if to.contains(ENDING) {
            let ending = item.ending();
            if ending.is_empty() {
                return None;
            }
            to = to.replace(ENDING, &ending.to_lowercase());
        }
        Some(folder.join(path(&to)?))
    }
}

/// A path that Windows can make, and that does not lead out of the folder it is joined to by `..`.
fn path(text: &str) -> Option<PathBuf> {
    let path = PathBuf::from(text.trim().replace('/', "\\"));
    let is_name = |part: Component| match part {
        Component::Normal(name) => name.to_str().is_some_and(|name| check_name(name).is_ok()),
        Component::Prefix(_) | Component::RootDir => path.is_absolute(),
        Component::CurDir | Component::ParentDir => false,
    };
    (path.components().next().is_some() && path.components().all(is_name)).then_some(path)
}

/// Where a file belongs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// No rule fits, or it is there already.
    Here,
    Folder(PathBuf),
    /// The rules of several folders send it back to where it came from, again and again.
    Circle,
}

type UsableRules<'a> = Vec<(Filter, &'a SortRule)>;

/// The rules of all folders, ready to use.
pub struct Sorter<'a> {
    folders: Vec<(Vec<String>, UsableRules<'a>)>,
    /// Seconds to add to world time for the user's clock at that time.
    clock: &'a dyn Fn(SystemTime) -> i64,
    /// The path without links and other names for the same folder.
    real: &'a dyn Fn(&Path) -> PathBuf,
}

impl<'a> Sorter<'a> {
    /// Rules that cannot be used are left out.
    pub fn new(
        all: &'a [FolderRules],
        clock: &'a dyn Fn(SystemTime) -> i64,
        real: &'a dyn Fn(&Path) -> PathBuf,
    ) -> Self {
        let usable = |rule: &'a SortRule| {
            let filter = Filter::new(&rule.names).ok()?;
            rule.problem().is_none().then_some((filter, rule))
        };
        let folder = |set: &'a FolderRules| (parts(&real(&set.folder)), set.rules.iter().filter_map(usable).collect());
        Self { folders: all.iter().map(folder).collect(), clock, real }
    }

    pub fn place(&self, folder: &Path, item: &Item) -> Place {
        let mut here = folder.to_owned();
        let mut seen = vec![parts(&(self.real)(folder))];
        let mut first = None;
        // Follows the file through the rules of the folders it would come to.
        while let Some(next) = self.next(&here, seen.last(), item) {
            let key = parts(&(self.real)(&next));
            if seen.last() == Some(&key) {
                break;
            }
            if seen.contains(&key) {
                return Place::Circle;
            }
            seen.push(key);
            first.get_or_insert_with(|| next.clone());
            here = next;
        }
        first.map_or(Place::Here, Place::Folder)
    }

    fn next(&self, here: &Path, key: Option<&Vec<String>>, item: &Item) -> Option<PathBuf> {
        let (_, rules) = self.folders.iter().find(|(folder, _)| Some(folder) == key)?;
        let fitting = rules.iter().filter(|(filter, _)| filter.fits(&item.name));
        fitting.filter_map(|(_, rule)| rule.target(here, item, self.clock)).next()
    }
}

/// Whether rules may move this item at all. `has` tells whether there is something with that name beside it.
pub fn is_sortable(item: &Item, has: &dyn Fn(&str) -> bool) -> bool {
    // Some browsers keep the last name for an empty file while the real one grows beside it.
    let is_kept_free = item.size == 0 && has(&format!("{}.part", item.name));
    item.kind == ItemKind::File && !item.hidden && !item.system && !is_kept_free && !is_unfinished(&item.name)
}

/// Whether programs give this name only to files that they still write.
pub fn is_unfinished(name: &str) -> bool {
    let name = name.to_lowercase();
    UNFINISHED.iter().any(|ending| name.ends_with(ending))
}

#[cfg(test)]
#[path = "../../tests/unit/organise/rules.rs"]
mod tests;
