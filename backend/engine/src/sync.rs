//! Finds out what must happen so that two folders hold the same. `operations` does it after the user has seen it.

use std::{io, path::Path};

use backend_core::{
    items::ItemPath,
    operations::{
        check_target,
        compare::{By, Difference, Side, pairs},
        sync::{Change, Known, Stop, Way, check, plan},
    },
    store::sync::Folders,
};
use backend_system::{folders::identify, operations::has_recycle_bin};

use crate::{Cancel, Running, Shared, operations::real, trees};

/// Replaced and deleted files go here when their drive has no Recycle Bin. It lies in the synced folder.
pub const KEPT: &str = "Foldlark kept files";

/// Syncs two folders.
#[derive(Clone)]
pub struct Sync {
    shared: Shared,
}

/// What looking at the folders tells the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Planning {
    /// Files and folders seen so far.
    Looking(u64),
    /// Always the last one, like the two below, unless it was cancelled.
    Ready(Plan),
    /// A side is empty that was not. Its drive is probably unplugged.
    Stopped(Side),
    Failed {
        /// `None` when it is about both.
        side: Option<Side>,
        code: &'static str,
    },
}

/// What a sync would do. The user may change it before it runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub folders: Folders,
    pub changes: Vec<Change>,
    /// Links and folders that could not be read. Nothing happens to them.
    pub left_out: u64,
    /// These folders were never synced, so nothing is known about deleted files.
    pub is_first: bool,
    /// Whether deleted files go to the Recycle Bin, left and right. Else they go to [`KEPT`].
    pub has_bin: [bool; 2],
}

impl Sync {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self { shared: shared.clone() }
    }

    /// Dropping the answer stops the work.
    pub fn plan(&self, left: ItemPath, right: ItemPath, way: Way) -> io::Result<Running<Planning>> {
        let sync = self.clone();
        Running::start("sync plan", move |events, cancel| {
            let mut found = |count| _ = events.send(Planning::Looking(count));
            match sync.look(&left, &right, way, cancel, &mut found) {
                Ok(Some(plan)) => events.send(plan),
                Ok(None) => true,
                Err((side, code)) => events.send(Planning::Failed { side, code }),
            };
        })
    }

    /// Forgets what these folders were like, so that the next look begins anew. Nothing is deleted then.
    pub fn begin_anew(&self, left: ItemPath, right: ItemPath) -> io::Result<Running<Result<(), &'static str>>> {
        let sync = self.clone();
        Running::start("sync anew", move |events, _| {
            let folders = folders(&left, &right);
            let saved = sync.shared.with_store(|store| store.save_synced(&folders, &[])).and_then(|saved| saved);
            events.send(saved.map_err(|error| error.code()));
        })
    }

    fn look(
        &self,
        left: &Path,
        right: &Path,
        way: Way,
        cancel: &Cancel,
        found: &mut dyn FnMut(u64),
    ) -> Result<Option<Planning>, (Option<Side>, &'static str)> {
        // A folder inside the other one would grow with every run.
        let (one, other) = (real(left), real(right));
        for (item, folder) in [(&one, &other), (&other, &one)] {
            check_target(std::slice::from_ref(item), folder).map_err(|error| (None, error.code()))?;
        }
        let read = trees::read_both([left, right], &[KEPT], cancel, found);
        let side = |at| Some(if at == 0 { Side::Left } else { Side::Right });
        let Some(([one, other], left_out)) = read.map_err(|(at, code)| (side(at), code))? else { return Ok(None) };
        let folders = folders(left, right);
        let known = self.known(&folders).map_err(|code| (None, code))?;
        let pairs = pairs(one, other, By::Date, &mut |_, _| None);
        if let Err(Stop::Empty(side)) = check(way, &pairs, &known) {
            return Ok(Some(Planning::Stopped(side)));
        }
        let changes = plan(way, pairs, &known);
        let has_bin = [left, right].map(has_recycle_bin);
        Ok(Some(Planning::Ready(Plan { folders, changes, left_out, is_first: known.is_empty(), has_bin })))
    }

    fn known(&self, folders: &Folders) -> Result<Vec<Known>, &'static str> {
        self.shared.with_store(|store| store.synced(folders)).and_then(|known| known).map_err(|error| error.code())
    }

    /// Remembers what is the same on both sides now. Whatever is not keeps what was known about it.
    pub(crate) fn remember(&self, folders: &Folders, cancel: &Cancel) -> Result<(), &'static str> {
        let (left, right) = (&folders.left.0, &folders.right.0);
        let read = trees::read_both([left, right], &[KEPT], cancel, &mut |_| {}).map_err(|(_, code)| code)?;
        let Some(([one, other], _)) = read else { return Ok(()) };
        let mut before: std::collections::HashMap<ItemPath, Known> =
            self.known(folders)?.into_iter().map(|known| (known.path.clone(), known)).collect();
        let now = pairs(one, other, By::Date, &mut |_, _| None).into_iter().filter_map(|pair| {
            let old = before.remove(&pair.path);
            match (pair.left, pair.right) {
                (Some(left), Some(right)) if pair.difference == Difference::Same => {
                    Some(Known { path: pair.path, left, right })
                }
                _ => old,
            }
        });
        let now: Vec<Known> = now.collect();
        // What could not be read is forgotten, so the next look deletes nothing there.
        self.shared.with_store(|store| store.save_synced(folders, &now)).and_then(|saved| saved).map_err(|e| e.code())
    }
}

/// Which folders are at these places now.
pub(crate) fn folders(left: &Path, right: &Path) -> Folders {
    let of = |path: &Path| (path.to_owned(), identify(path).ok().and_then(|known| known.identity));
    Folders { left: of(left), right: of(right) }
}

#[cfg(test)]
#[path = "../tests/unit/sync.rs"]
mod tests;
