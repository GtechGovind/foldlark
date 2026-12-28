//! Finds the best names for the typed words.

use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, RwLockReadGuard,
        atomic::{AtomicUsize, Ordering},
    },
    time::SystemTime,
};

use backend_core::{
    items::Item,
    logs::{Job, events},
    search::{Words, is_of_system, rank},
};
use memchr::memmem::Finder;
use rayon::prelude::*;

use crate::{drive::Drive, drive::list::HIDDEN, names::Names, names::ROOT, names::paths::Paths, read};

/// Names that one thread looks through before it asks for more work.
const PART: usize = 32 * 1024;
/// The same for a pattern, which may take a thousand times longer for one name. Stopping waits for one part.
const PATTERN_PART: usize = 1024;
/// Matches kept for the next letter. With more than this, a full search is as fast.
const KEEP: usize = 200_000;

/// Where to look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Everywhere,
    /// Directly inside this folder.
    Folder(PathBuf),
    /// Inside this folder and all folders below it. For a drive, its top folder.
    Below(PathBuf),
}

/// One result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    pub item: Item,
    /// Results with a higher rank are shown first.
    pub rank: u64,
}

/// The best results, best first.
#[derive(Clone, Debug, Default)]
pub struct Results {
    pub found: Vec<Found>,
    /// How many names matched in all.
    pub total: usize,
}

/// The matches of the last search. When letters are added, only these are looked at again.
#[derive(Default)]
pub struct Previous(Mutex<Option<Matches>>);

impl Previous {
    fn lock(&self) -> MutexGuard<'_, Option<Matches>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Matches {
    words: Words,
    scope: Scope,
    /// The state of each drive then, or `None` when it was not searched.
    changes: Vec<Option<u64>>,
    /// Drive and entry.
    entries: Vec<(u32, u32)>,
}

/// A result before its path is built: rank, then drive and entry so that the order is always the same.
type Candidate = (u64, Reverse<(u32, u32)>);

/// What one thread found.
#[derive(Default)]
struct Part {
    best: BinaryHeap<Reverse<Candidate>>,
    entries: Vec<(u32, u32)>,
    total: usize,
    /// The last folder that was checked against the scope, and the answer. Neighbours share a folder.
    folder: Option<(u32, bool)>,
    /// The same for whether what is in it is aside.
    aside: Option<(u32, bool)>,
    /// Room for the path of a folder.
    path: Vec<u8>,
}

/// One search over the names of all drives that are connected.
struct Run<'a> {
    names: Vec<Option<RwLockReadGuard<'a, Names>>>,
    /// Which folders have what was typed for the path, for each drive. Empty when nothing was.
    paths: Vec<Paths>,
    words: &'a Words,
    finder: Finder<'a>,
    /// The drive and folder to stay in, and whether folders below it count too.
    within: Option<(u32, u32, bool)>,
    limit: usize,
    now: u32,
    /// Matches so far. Above `KEEP` nobody needs to remember them any more.
    matches: AtomicUsize,
}

/// The best `limit` results. `None` when `stopped` said so.
pub fn search(
    drives: &[Arc<Drive>],
    previous: &Previous,
    words: &Words,
    scope: &Scope,
    limit: usize,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Option<Results> {
    let job = Job::start(events::SEARCH_RUN);
    let names: Vec<_> = drives.iter().map(|drive| drive.is_online().then(|| read(&drive.names))).collect();
    let within = match scope {
        Scope::Everywhere => None,
        Scope::Folder(path) | Scope::Below(path) => {
            let Some((drive, folder)) = locate(drives, &names, path) else {
                job.done(Some(0));
                return Some(Results::default());
            };
            Some((drive, folder, matches!(scope, Scope::Below(_))))
        }
    };
    let changes: Vec<_> = names.iter().map(|names| names.as_ref().map(|names| names.changes)).collect();
    let run = Run {
        paths: Paths::all(words, drives, &names),
        names,
        words,
        finder: Finder::new(words.longest()),
        within,
        limit,
        now: now(),
        matches: AtomicUsize::new(0),
    };

    // A look for typing mistakes leaves out what the next letter needs.
    let last = if words.is_near() { None } else { previous.lock().take() };
    let part = match last {
        Some(last) if last.scope == *scope && last.changes == changes && words.narrows(&last.words) => {
            run.look_again(&last.entries, stopped)
        }
        _ => run.look_everywhere(stopped),
    };
    if stopped() {
        return None;
    }
    if part.entries.len() == part.total && !words.is_near() {
        let matches = Matches { words: words.clone(), scope: scope.clone(), changes, entries: part.entries };
        *previous.lock() = Some(matches);
    }
    let best = part.best.into_sorted_vec();
    let found = best.iter().filter_map(|Reverse((rank, Reverse((drive, id))))| {
        let names = run.names[*drive as usize].as_ref()?;
        let path = names.path(*id, &drives[*drive as usize].root);
        Some(Found { path, item: names.item(*id), rank: *rank })
    });
    let results = Results { found: found.collect(), total: part.total };
    job.done(Some(results.total as u64));
    Some(results)
}

impl Run<'_> {
    fn look_everywhere(&self, stopped: &(dyn Fn() -> bool + Sync)) -> Part {
        let mut parts: Vec<(u32, &Names, Range<usize>)> = Vec::new();
        for (drive, names) in self.names.iter().enumerate() {
            let Some(names) = names else { continue };
            if self.within.is_some_and(|(only, ..)| only != drive as u32) {
                continue;
            }
            let count = names.parents.len();
            let step = if self.words.has_patterns() { PATTERN_PART } else { PART };
            parts.extend((0..count).step_by(step).map(|at| (drive as u32, &**names, at..count.min(at + step))));
        }
        self.join(parts.into_par_iter().fold(Part::default, |mut part, (drive, names, ids)| {
            if !stopped() {
                let before = part.total;
                self.scan(&mut part, drive, names, ids);
                self.matches.fetch_add(part.total - before, Ordering::Relaxed);
            }
            part
        }))
    }

    fn look_again(&self, entries: &[(u32, u32)], stopped: &(dyn Fn() -> bool + Sync)) -> Part {
        self.join(entries.par_chunks(PART / 8).fold(Part::default, |mut part, entries| {
            for (drive, id) in entries {
                if let Some(names) = &self.names[*drive as usize]
                    && !stopped()
                {
                    self.check(&mut part, *drive, names, *id);
                }
            }
            part
        }))
    }

    fn join(&self, parts: impl ParallelIterator<Item = Part>) -> Part {
        parts.reduce(Part::default, |mut all, part| {
            all.total += part.total;
            if all.total <= KEEP {
                all.entries.extend(part.entries);
            }
            for Reverse(candidate) in part.best {
                all.offer(candidate, self.limit);
            }
            all
        })
    }

    /// Runs over the block of names and stops only where the longest word is.
    fn scan(&self, part: &mut Part, drive: u32, names: &Names, ids: Range<usize>) {
        let block = &names.block;
        let end = block.end(ids.end as u32 - 1);
        let mut id = ids.start;
        let mut at = block.starts[id] as usize;
        while let Some(hit) = self.finder.find(&block.text[at..end]) {
            let hit = (at + hit) as u32;
            while block.starts.get(id + 1).is_some_and(|next| *next <= hit) {
                id += 1;
            }
            self.check(part, drive, names, id as u32);
            id += 1;
            if id >= ids.end {
                break;
            }
            at = block.starts[id] as usize;
        }
    }

    fn check(&self, part: &mut Part, drive: u32, names: &Names, id: u32) {
        let (name, at) = (names.block.small(id), id as usize);
        // The top folder and erased entries have no name. Only a search without words comes across them.
        if name.first().is_none_or(|letter| *letter == 0) {
            return;
        }
        let fits = self.words.fits(name, names.is_folder(id), names.size(id), names.modified[at], self.now);
        let Some(place) = fits else { return };
        // Everything on the drive is below its top folder.
        if let Some((_, folder, below)) = self.within.filter(|within| (within.1, within.2) != (ROOT, true)) {
            let parent = names.parents[id as usize];
            let known = part.folder.filter(|(last, _)| *last == parent);
            let (_, inside) =
                *part.folder.insert(known.unwrap_or_else(|| (parent, is_within(names, parent, folder, below))));
            if !inside {
                return;
            }
        }
        if self.words.has_paths() {
            let paths = &self.paths[drive as usize];
            if !paths.has(names, names.parents[at], self.words, &mut part.path) {
                return;
            }
        }
        part.total += 1;
        if self.matches.load(Ordering::Relaxed) <= KEEP {
            part.entries.push((drive, id));
        }
        let candidate = |is_aside| {
            let rank = rank(place, names.modified[at], names.depths[at], self.now, is_aside);
            (rank, Reverse((drive, id)))
        };
        // Going up through the folders takes time, so only for what may get into the list.
        if part.has_room_for(candidate(false), self.limit) {
            let parent = names.parents[at];
            let known = part.aside.filter(|(last, _)| *last == parent);
            let (_, is_inside_aside) = *part.aside.insert(known.unwrap_or_else(|| (parent, is_aside(names, parent))));
            part.offer(candidate(is_inside_aside || names.flags[at] & HIDDEN != 0), self.limit);
        }
    }
}

impl Part {
    fn has_room_for(&self, candidate: Candidate, limit: usize) -> bool {
        self.best.len() < limit || self.best.peek().is_some_and(|worst| candidate > worst.0)
    }

    fn offer(&mut self, candidate: Candidate, limit: usize) {
        if self.best.len() < limit {
            self.best.push(Reverse(candidate));
        } else if let Some(mut worst) = self.best.peek_mut()
            && candidate > worst.0
        {
            *worst = Reverse(candidate);
        }
    }
}

/// Whether a folder or one around it is hidden, or belongs to Windows or to programs.
fn is_aside(names: &Names, mut id: u32) -> bool {
    while id != ROOT {
        let parent = names.parents[id as usize];
        if names.flags[id as usize] & HIDDEN != 0 || parent == ROOT && is_of_system(names.block.small(id)) {
            return true;
        }
        id = parent;
    }
    false
}

/// True when `parent` is the folder to search, or somewhere below it.
fn is_within(names: &Names, mut parent: u32, folder: u32, below: bool) -> bool {
    while below && parent != folder && parent != ROOT {
        parent = names.parents[parent as usize];
    }
    parent == folder
}

/// The drive and entry number of a folder.
fn locate(drives: &[Arc<Drive>], names: &[Option<RwLockReadGuard<Names>>], path: &Path) -> Option<(u32, u32)> {
    drives.iter().zip(names).enumerate().find_map(|(at, (drive, names))| {
        let id = names.as_ref()?.find(path.strip_prefix(&drive.root).ok()?)?;
        Some((at as u32, id))
    })
}

/// Seconds since 1970.
pub fn now() -> u32 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    u32::try_from(since.as_secs()).unwrap_or(u32::MAX)
}

#[cfg(test)]
#[path = "../../tests/unit/names/search.rs"]
mod tests;
