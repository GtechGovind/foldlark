//! Files and apps that were used together, so that all of them can be opened again at once.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    path::Path,
    time::{Duration, SystemTime},
};

use super::{Known, never::Blocked, never::path_key};
use crate::items::{ItemKind, ItemPath};

/// A longer pause than this ends what belongs together.
const PAUSE: Duration = Duration::from_secs(45 * 60);
/// Files of a project from its last day of work.
const WORK_DAY: Duration = Duration::from_secs(12 * 60 * 60);
const LOOK_BACK: Duration = Duration::from_secs(14 * 24 * 60 * 60);
/// More would fill the screen with windows.
const MOST_FILES: usize = 5;
const MOST_APPS: usize = 3;
/// How many are offered.
const MOST: usize = 4;

/// What was used together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Together {
    /// The folder all files are in. `None` for what was open at the same time.
    pub project: Option<ItemPath>,
    /// The last used first, like the apps.
    pub files: Vec<ItemPath>,
    /// Apps by their id.
    pub apps: Vec<String>,
    pub used: SystemTime,
}

enum What<'a> {
    File(&'a ItemPath, String),
    App(&'a str),
}

/// What was open last comes first, then the projects, the last used one first.
///
/// `None` when stopped. `exists` is asked only about files that would be offered.
pub(super) fn find(
    known: &Known,
    blocked: &Blocked,
    exists: &dyn Fn(&Path) -> bool,
    stopped: &dyn Fn() -> bool,
) -> Option<Vec<Together>> {
    let plain: HashSet<String> = known.fits.iter().flat_map(|fits| fits.plain).map(|folder| path_key(folder)).collect();
    let is_near = |time: SystemTime| time <= known.now && time + LOOK_BACK >= known.now;
    let files = known.history.iter().chain(known.windows_recent).filter(|one| one.kind == ItemKind::File);
    let files = files.filter(|one| is_near(one.time)).filter_map(|one| {
        let key = path_key(&one.path);
        (!blocked.has_item(&key, one.kind)).then_some((one.time, What::File(&one.path, key)))
    });
    let apps = known.apps.iter().filter(|app| !blocked.has_app(&app.id.to_lowercase()));
    let apps = apps.filter_map(|app| Some((app.last_used.filter(|time| is_near(*time))?, What::App(&app.id))));
    let mut uses: Vec<(SystemTime, What)> = files.chain(apps).collect();
    uses.sort_by_key(|one| Reverse(one.0));
    if stopped() {
        return None;
    }

    let mut found: Vec<Together> = last_open(&uses, exists).into_iter().collect();
    for project in projects(&uses, &plain, exists) {
        if stopped() {
            return None;
        }
        let is_known = found.iter().any(|one| one.apps.is_empty() && one.files == project.files);
        if found.len() < MOST && !is_known {
            found.push(project);
        }
    }
    Some(found)
}

/// The last time that several things were used without a long pause.
fn last_open(uses: &[(SystemTime, What)], exists: &dyn Fn(&Path) -> bool) -> Option<Together> {
    let mut start = 0;
    while start < uses.len() {
        let mut end = start + 1;
        while uses.get(end).is_some_and(|next| uses[end - 1].0.duration_since(next.0).is_ok_and(|gap| gap <= PAUSE)) {
            end += 1;
        }
        let files = distinct(&uses[start..end], exists);
        let mut apps: Vec<String> = Vec::new();
        for (_, what) in &uses[start..end] {
            if let What::App(id) = what
                && apps.len() < MOST_APPS
                && !apps.iter().any(|known| known.eq_ignore_ascii_case(id))
            {
                apps.push((*id).to_owned());
            }
        }
        let folders: HashSet<Option<&Path>> = files.iter().map(|file| file.parent()).collect();
        // Files of one folder alone are a project, which says more.
        if files.len() + apps.len() > 1 && (folders.len() > 1 || !apps.is_empty() && !files.is_empty()) {
            return Some(Together { project: None, files, apps, used: uses[start].0 });
        }
        start = end;
    }
    None
}

fn projects<'a>(
    uses: &'a [(SystemTime, What)],
    plain: &HashSet<String>,
    exists: &'a dyn Fn(&Path) -> bool,
) -> impl Iterator<Item = Together> + 'a {
    let mut order: Vec<&str> = Vec::new();
    let mut folders: HashMap<&str, Vec<&(SystemTime, What)>> = HashMap::new();
    for one in uses {
        let What::File(_, key) = &one.1 else { continue };
        let Some((folder, _)) = key.rsplit_once('\\') else { continue };
        // A drive has no name of its own, and Downloads holds everything.
        if folder.ends_with(':') || plain.contains(folder) {
            continue;
        }
        let inside = folders.entry(folder).or_default();
        if inside.is_empty() {
            order.push(folder);
        }
        // The first one is the last use, because all are sorted.
        if inside.first().is_none_or(|last| last.0.duration_since(one.0).is_ok_and(|gap| gap <= WORK_DAY)) {
            inside.push(one);
        }
    }
    let inside: Vec<_> = order.into_iter().filter_map(|folder| folders.remove(folder)).collect();
    inside.into_iter().filter_map(move |uses| {
        let used = uses.first()?.0;
        let files = distinct(uses.iter().copied(), exists);
        let project = files.first().filter(|_| files.len() > 1)?.parent()?.to_owned();
        Some(Together { project: Some(project), files, apps: Vec::new(), used })
    })
}

/// The files that are still there, each once.
fn distinct<'a>(
    uses: impl IntoIterator<Item = &'a (SystemTime, What<'a>)>,
    exists: &dyn Fn(&Path) -> bool,
) -> Vec<ItemPath> {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for (_, what) in uses {
        if let What::File(path, key) = what
            && files.len() < MOST_FILES
            && seen.insert(key)
            && exists(path)
        {
            files.push((*path).clone());
        }
    }
    files
}

#[cfg(test)]
#[path = "../../tests/unit/home/together.rs"]
mod tests;
