//! Finds files and folders by their names: in the index, in the folders themselves, and among what has a tag.

use std::{
    cmp::Reverse,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use backend_core::{
    items::{Item, ItemKind},
    logs::{Job, events},
    organise::{ListKind, Organised},
    search::{Words, is_near, is_within, rank, small_letter},
};
use backend_index::{Found, Results, Scope, search_folder};
use backend_system::{
    apps::{Area, ask_windows_search},
    folders::{list_folder, read_item},
};

use crate::{
    Cancel,
    session::{Session, find_drives},
    unignored::Unignored,
};

/// Names with a small typing mistake are only added when fewer than this were found as typed.
const FEW: usize = 10;
/// Nobody waits longer for a pattern that is hard to compare.
const PATIENCE: Duration = Duration::from_secs(10);

/// The best `limit` names in the index. `None` when cancelled.
pub fn in_index(
    session: &Session,
    words: &Words,
    scope: &Scope,
    limit: usize,
    unignored: &mut Unignored,
    cancel: &Cancel,
) -> Result<Option<Results>, &'static str> {
    in_index_for(PATIENCE, session, words, scope, limit, unignored, cancel)
}

/// The same, but a pattern that takes longer than `patience` ends with an error.
fn in_index_for(
    patience: Duration,
    session: &Session,
    words: &Words,
    scope: &Scope,
    limit: usize,
    unignored: &mut Unignored,
    cancel: &Cancel,
) -> Result<Option<Results>, &'static str> {
    let end = words.has_patterns().then(|| Instant::now() + patience);
    let is_late = || end.is_some_and(|end| Instant::now() >= end);
    let mut look = |words: &Words| {
        let stopped = || cancel.is_stopped() || is_late();
        unignored.best(limit, |limit| session.index.search(words, scope, limit, &stopped))
    };
    let mut found = look(words);
    if found.as_ref().is_some_and(|found| found.total < FEW)
        && let Some(words) = words.nearly()
    {
        found = look(&words);
    }
    if found.is_none() && !cancel.is_stopped() { Err("too_slow") } else { Ok(found) }
}

/// Reads the folders themselves and gives out everything that matches, names with a typing mistake at the end.
pub fn in_folders(
    words: &Words,
    scope: &Scope,
    unignored: &mut Unignored,
    stopped: &dyn Fn() -> bool,
    give: &mut dyn FnMut(Vec<Found>),
) -> Result<(), &'static str> {
    let nearly = words.nearly();
    let (mut count, mut near) = (0, Vec::new());
    let mut add = |found: Vec<Found>| {
        let (close, exact): (Vec<_>, Vec<_>) = unignored.only(found).into_iter().partition(|one| is_near(one.rank));
        count += exact.len();
        // They are only for when there is little else, so most of them are not even kept.
        if count < FEW {
            near.extend(close);
        } else {
            near.clear();
        }
        if !exact.is_empty() {
            give(exact);
        }
    };
    let words = nearly.as_ref().unwrap_or(words);
    match scope {
        Scope::Folder(folder) => in_one_folder(folder, words, stopped, &mut add)?,
        Scope::Below(folder) => {
            search_folder(folder, words, stopped, &mut add).map_err(|error| error.code())?;
        }
        Scope::Everywhere => {
            let mut drives = Vec::new();
            find_drives(stopped, &mut |drive| drives.push(drive));
            for drive in drives {
                // One drive that cannot be read must not hide the others. It is logged there.
                let _ = search_folder(&drive, words, stopped, &mut add);
            }
        }
    }
    if !near.is_empty() {
        give(near);
    }
    Ok(())
}

/// Searches only the items directly inside `folder`.
fn in_one_folder(
    folder: &Path,
    words: &Words,
    stopped: &dyn Fn() -> bool,
    found: &mut dyn FnMut(Vec<Found>),
) -> Result<(), &'static str> {
    let (job, now) = (Job::start(events::SEARCH_RUN), seconds(Some(SystemTime::now())));
    let mut total = 0;
    let is_wanted = words.is_in(folder);
    let result = list_folder(folder, stopped, &mut |items| {
        let matches = items.into_iter().filter(|_| is_wanted).filter_map(|item| {
            let rank = rank_of(words, &item, 1, now)?;
            Some(Found { path: folder.join(&item.name), item, rank })
        });
        let matches: Vec<Found> = matches.collect();
        total += matches.len() as u64;
        if !matches.is_empty() {
            found(matches);
        }
    });
    match result {
        Ok(Some(_)) => job.done(Some(total)),
        // Dropping the job logs that it was cancelled.
        Ok(None) => {}
        Err(error) => {
            job.failed(error.code());
            return Err(error.code());
        }
    }
    Ok(())
}

/// The best `limit` items that have all tags of `words`. `None` when cancelled.
pub fn with_tags(
    now: &Organised,
    words: &Words,
    scope: &Scope,
    limit: usize,
    unignored: &mut Unignored,
    cancel: &Cancel,
) -> Option<Results> {
    let job = Job::start(events::SEARCH_RUN);
    let (nearly, time) = (words.nearly(), seconds(Some(SystemTime::now())));
    let words = nearly.as_ref().unwrap_or(words);
    let mut found = Vec::new();
    for path in tagged(now, words, scope) {
        if cancel.is_stopped() {
            return None;
        }
        // One that is gone, or on a drive that is not here now, is left out.
        let Ok(item) = read_item(&path) else { continue };
        let depth = u8::try_from(path.components().count()).unwrap_or(u8::MAX);
        found.extend(rank_of(words, &item, depth, time).map(|rank| Found { path, item, rank }));
    }
    let mut found = unignored.only(found);
    found.sort_unstable_by_key(|found| Reverse(found.rank));
    let exact = found.partition_point(|found| !is_near(found.rank));
    if exact >= FEW {
        found.truncate(exact);
    }
    let total = found.len();
    found.truncate(limit);
    job.done(Some(total as u64));
    Some(Results { found, total })
}

/// Where everything is that has all tags of `words`, inside `scope` and the typed folders.
pub fn tagged(now: &Organised, words: &Words, scope: &Scope) -> Vec<PathBuf> {
    let lists: Option<Vec<_>> = words.tags().iter().map(|name| tag(now, name)).collect();
    let Some(lists) = lists else { return Vec::new() };
    let Some((first, others)) = lists.split_first() else { return Vec::new() };
    let is_here = |path: &Path| match scope {
        Scope::Everywhere => true,
        Scope::Folder(folder) => {
            path.parent().is_some_and(|above| is_within(above, folder) && is_within(folder, above))
        }
        Scope::Below(folder) => path.parent().is_some_and(|above| is_within(above, folder)),
    };
    let has_others =
        |path: &Path| others.iter().all(|list| now.of(path).is_some_and(|marks| marks.lists.contains(list)));
    let items = now.items_of(*first).map(|item| &item.path);
    let wanted =
        items.filter(|path| is_here(path) && has_others(path) && path.parent().is_some_and(|above| words.is_in(above)));
    wanted.cloned().collect()
}

/// The tag with this name in small letters.
fn tag(now: &Organised, name: &str) -> Option<backend_core::organise::ListId> {
    let is_it = |own: &str| own.chars().map(small_letter).eq(name.chars());
    now.lists.iter().find(|list| list.kind == ListKind::Tag && is_it(&list.name)).map(|list| list.id)
}

/// The first tag in `words` that does not exist.
pub fn unknown_tag<'a>(now: &Organised, words: &'a Words) -> Option<&'a str> {
    words.tags().iter().find(|name| tag(now, name).is_none()).map(String::as_str)
}

/// Asks Windows Search for the best `limit` names. An error when it does not answer.
pub fn in_windows(
    words: &Words,
    scope: &Scope,
    limit: usize,
    unignored: &mut Unignored,
    cancel: &Cancel,
) -> Result<Results, &'static str> {
    let area = match scope {
        Scope::Everywhere => Area::Everywhere,
        Scope::Folder(folder) => Area::Folder(folder),
        Scope::Below(folder) => Area::Below(folder),
    };
    let job = Job::start(events::SEARCH_RUN);
    let paths = match ask_windows_search(&words.each().collect::<Vec<_>>(), area, limit) {
        Ok(paths) => paths,
        Err(code) => {
            job.failed(code);
            return Err(code);
        }
    };
    let now = seconds(Some(SystemTime::now()));
    let mut found = Vec::new();
    for path in paths {
        if cancel.is_stopped() {
            return Ok(Results::default());
        }
        // Its list can be behind, so each file is looked at. That also tells its size and date.
        let Ok(item) = read_item(&path) else { continue };
        found.extend(rank_of(words, &item, 1, now).map(|rank| Found { path, item, rank }));
    }
    let mut found = unignored.only(found);
    found.sort_unstable_by_key(|found| Reverse(found.rank));
    job.done(Some(found.len() as u64));
    Ok(Results { total: found.len(), found })
}

/// The rank of an item, or `None` when it is not what was asked for.
fn rank_of(words: &Words, item: &Item, depth: u8, now: u32) -> Option<u64> {
    let small: String = item.name.chars().map(small_letter).collect();
    let modified = seconds(item.modified);
    let place = words.fits(small.as_bytes(), item.kind == ItemKind::Folder, item.size, modified, now)?;
    Some(rank(place, modified, depth, now, item.hidden))
}

/// Since 1970.
fn seconds(time: Option<SystemTime>) -> u32 {
    let since = time.and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok());
    since.map_or(0, |since| u32::try_from(since.as_secs()).unwrap_or(u32::MAX))
}

#[cfg(test)]
#[path = "../tests/unit/names.rs"]
mod tests;
