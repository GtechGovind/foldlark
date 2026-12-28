//! What fills a folder: its largest parts and files, and the folders with nothing in them.

use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    path::{Path, PathBuf},
};

use crate::{
    drive::list::HIDDEN,
    names::{
        Names, ROOT,
        search::Found,
        totals::{Total, total, walk},
    },
};

/// A file or folder directly inside the folder that was asked about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub path: PathBuf,
    pub is_folder: bool,
    pub total: Total,
}

/// Sizes are what the files take on this PC: those only in the cloud take nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Space {
    /// The largest first. Together they can be more than `total`, when a file has names in several of them.
    pub parts: Vec<Part>,
    pub total: Total,
    /// The largest files at any depth.
    pub largest: Vec<Found>,
}

/// The largest `most` parts and files of `folder`. `None` when `stopped` said so.
pub fn space(names: &Names, root: &Path, folder: u32, most: usize, stopped: &dyn Fn() -> bool) -> Option<Space> {
    let mut best = BinaryHeap::new();
    let all = walk(names, folder, true, stopped, &mut |id, bytes| {
        // Turned around, so that the smallest one is on top and can be replaced.
        let row = Reverse((bytes, id));
        if best.len() < most {
            best.push(row);
        } else if let Some(mut worst) = best.peek_mut()
            && row < *worst
        {
            *worst = row;
        }
    })?;
    let mut parts = Vec::new();
    for id in names.children(folder) {
        let is_folder = names.is_folder(id);
        let total = if !is_folder {
            Total { bytes: names.size_here(id), files: 1, is_partial: false }
        } else if names.is_link(id) {
            // What it leads to is counted where it really is.
            continue;
        } else {
            total(names, id, true, stopped)?
        };
        parts.push((id, is_folder, total));
    }
    parts.sort_by_key(|(id, _, total)| (Reverse(total.bytes), *id));
    parts.truncate(most);
    let part = |(id, is_folder, total)| Part { path: names.path(id, root), is_folder, total };
    let found = |Reverse((rank, id))| Found { path: names.path(id, root), item: names.item(id), rank };
    (!stopped()).then(|| Space {
        parts: parts.into_iter().map(part).collect(),
        total: all,
        largest: best.into_sorted_vec().into_iter().map(found).collect(),
    })
}

/// Folders below `folder` that hold no file at any depth, only the topmost of each. Hidden files count as files, and so
/// does whatever is not known for sure. Hidden folders and those in `skip` belong to programs and are left alone.
pub fn empty_folders(
    names: &Names,
    root: &Path,
    folder: u32,
    skip: &[u32],
    most: usize,
    stopped: &dyn Fn() -> bool,
) -> Option<Vec<PathBuf>> {
    let mut is_used = vec![false; names.parents.len()];
    for id in 0..names.parents.len() as u32 {
        if id.is_multiple_of(4096) && stopped() {
            return None;
        }
        if id == ROOT || !names.is_alive(id) {
            continue;
        }
        let counts = !names.is_folder(id)
            || names.flags[id as usize] & HIDDEN != 0
            || names.is_closed(id)
            || names.is_unread(id)
            || skip.contains(&id);
        let mut at = if counts { id } else { continue };
        // Everything above it is used too. The rest of the way is marked already when one is.
        while at != ROOT && !std::mem::replace(&mut is_used[at as usize], true) {
            at = names.parents[at as usize];
        }
    }
    let (mut empty, mut waiting) = (Vec::new(), vec![folder]);
    while let Some(folder) = waiting.pop() {
        for id in names.children(folder).filter(|id| names.is_folder(*id)) {
            if !is_used[id as usize] {
                empty.push(names.path(id, root));
                if empty.len() == most {
                    return Some(empty);
                }
            } else if names.flags[id as usize] & HIDDEN == 0 && !names.is_closed(id) && !skip.contains(&id) {
                waiting.push(id);
            }
        }
    }
    empty.sort();
    Some(empty)
}

#[cfg(test)]
#[path = "../../tests/unit/names/space.rs"]
mod tests;
