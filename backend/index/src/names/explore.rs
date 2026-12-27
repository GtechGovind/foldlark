//! What the names tell about the drives: which kinds take the room, and the largest and newest files.

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
    sync::{Arc, RwLockReadGuard},
};

use crate::{
    drive::Drive,
    names::{Names, REMOVED, search::Found},
    read,
};

/// Longer than any real ending. What comes after the last dot is part of the name then.
const LONGEST_ENDING: usize = 12;

/// A question about all drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Explore {
    /// Which kinds of files take the most room.
    Kinds,
    Largest,
    Newest,
}

/// The answer to an [`Explore`], the most first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Explored {
    Kinds(Vec<KindShare>),
    Files(Vec<Found>),
}

/// All files with one ending.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindShare {
    /// In small letters without the dot, such as "jpg". Empty for files without one.
    pub ending: String,
    pub files: u64,
    pub bytes: u64,
}

type Held<'a> = Vec<(&'a Drive, RwLockReadGuard<'a, Names>)>;

/// The first `limit` rows of `view`. `None` when `stopped` said so.
pub fn explore(drives: &[Arc<Drive>], view: Explore, limit: usize, stopped: &dyn Fn() -> bool) -> Option<Explored> {
    let online = drives.iter().filter(|drive| drive.is_online());
    let held: Held = online.map(|drive| (&**drive, read(&drive.names))).collect();
    let files = |value: fn(&Names, u32) -> u64| first(&held, limit, stopped, value).map(Explored::Files);
    match view {
        Explore::Kinds => kinds(&held, limit, stopped).map(Explored::Kinds),
        Explore::Largest => files(Names::size),
        Explore::Newest => files(|names, id| names.modified[id as usize].into()),
    }
}

fn kinds(drives: &Held, limit: usize, stopped: &dyn Fn() -> bool) -> Option<Vec<KindShare>> {
    // Files, then bytes.
    let mut kinds: HashMap<&[u8], (u64, u64)> = HashMap::new();
    for (_, names) in drives {
        for id in files(names, stopped) {
            let kind = kinds.entry(ending(names.block.small(id))).or_default();
            kind.0 += 1;
            kind.1 += names.size(id);
        }
    }
    let mut kinds: Vec<KindShare> = kinds
        .into_iter()
        .map(|(ending, (files, bytes))| KindShare { ending: String::from_utf8_lossy(ending).into(), files, bytes })
        .collect();
    kinds.sort_unstable_by(|a, b| (b.bytes, b.files, &a.ending).cmp(&(a.bytes, a.files, &b.ending)));
    kinds.truncate(limit);
    (!stopped()).then_some(kinds)
}

/// The files with the highest `value`.
fn first(drives: &Held, limit: usize, stopped: &dyn Fn() -> bool, value: fn(&Names, u32) -> u64) -> Option<Vec<Found>> {
    let mut best = BinaryHeap::new();
    for (drive, (_, names)) in drives.iter().enumerate() {
        for id in files(names, stopped) {
            // Turned around, so that the worst one is on top and can be replaced.
            let row = Reverse((value(names, id), drive, id));
            if best.len() < limit {
                best.push(row);
            } else if let Some(mut worst) = best.peek_mut()
                && row < *worst
            {
                *worst = row;
            }
        }
    }
    let found = best.into_sorted_vec().into_iter().map(|Reverse((rank, drive, id))| {
        let (drive, names) = &drives[drive];
        Found { path: names.path(id, &drive.root), item: names.item(id), rank }
    });
    (!stopped()).then(|| found.collect())
}

/// Every file of a drive, until `stopped`.
fn files<'a>(names: &'a Names, stopped: &'a dyn Fn() -> bool) -> impl Iterator<Item = u32> + 'a {
    let ids = (0..names.parents.len() as u32).take_while(|id| id % 4096 != 0 || !stopped());
    ids.filter(|id| names.flags[*id as usize] & REMOVED == 0 && !names.is_folder(*id))
}

/// What follows the last dot, unless the name begins with it.
fn ending(name: &[u8]) -> &[u8] {
    match name.iter().rposition(|letter| *letter == b'.') {
        Some(dot) if dot > 0 && name.len() - dot - 1 <= LONGEST_ENDING => &name[dot + 1..],
        _ => &[],
    }
}

#[cfg(test)]
#[path = "../../tests/unit/names/explore.rs"]
mod tests;
