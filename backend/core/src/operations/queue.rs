//! Which jobs may run side by side, and which has to wait for which.
//!
//! Two jobs that touch the same file run one after the other, in the order of the user. A slow drive does one job
//! at a time, because two at once would make its head jump between them.

use super::paths;
use std::path::Path;

/// What a job needs while it runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Claims {
    /// Sorted. Each ends with a `\`, so that a folder is the start of everything inside it.
    reads: Vec<String>,
    writes: Vec<String>,
    /// Slow drives that it keeps busy.
    drives: Vec<String>,
    /// Nobody can say what it touches, such as an undo.
    everything: bool,
}

impl Claims {
    /// A job that must run alone.
    pub fn everything() -> Self {
        Self { everything: true, ..Self::default() }
    }

    /// Links and short names in the paths must be resolved already. `drives` are the slow ones only.
    pub fn new<'a>(
        reads: impl IntoIterator<Item = &'a Path>,
        writes: impl IntoIterator<Item = &'a Path>,
        drives: Vec<String>,
    ) -> Self {
        Self {
            reads: sorted(reads.into_iter().collect()),
            writes: sorted(writes.into_iter().collect()),
            drives,
            everything: false,
        }
    }

    /// The same, with these slow drives.
    pub fn with_drives(self, drives: Vec<String>) -> Self {
        Self { drives, ..self }
    }

    /// Both touch the same item, and at least one of them changes it.
    pub fn share_files(&self, other: &Self) -> bool {
        self.everything
            || other.everything
            || overlap(&self.writes, &other.writes)
            || overlap(&self.writes, &other.reads)
            || overlap(&self.reads, &other.writes)
    }

    /// Both would keep one slow drive busy.
    pub fn share_drive(&self, other: &Self) -> bool {
        self.drives.iter().any(|drive| other.drives.contains(drive))
    }
}

fn sorted(paths: Vec<&Path>) -> Vec<String> {
    let mut all: Vec<String> = paths.iter().map(|path| paths::parts(path).join("\\") + "\\").collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// Whether an item of one list is an item of the other, lies inside one, or holds one.
fn overlap(one: &[String], other: &[String]) -> bool {
    let (few, many) = if one.len() < other.len() { (one, other) } else { (other, one) };
    few.iter().any(|path| {
        let holds_one = many.get(many.partition_point(|known| known < path)).is_some_and(|next| next.starts_with(path));
        let mut above = path.match_indices('\\').map(|(at, _)| &path[..=at]);
        holds_one || above.any(|folder| many.binary_search_by(|known| known.as_str().cmp(folder)).is_ok())
    })
}

#[cfg(test)]
#[path = "../../tests/unit/operations/queue.rs"]
mod tests;
