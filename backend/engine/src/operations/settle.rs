//! Looks at steps that were cut off when the app was killed, before any new work.

use std::{collections::HashSet, path::Path};

use backend_core::{
    items::{ItemKind, ItemPath},
    operations::{
        OperationError as CoreError, Step,
        journal::{self, CutOffStep},
        names::keep_both_name,
        undo::was_done,
    },
    store::Store,
};
use backend_system::operations::{self as system, OperationError};

use super::{History, Operations, look, remote::is_on_server, seen::Seen};
use crate::Cancel;

#[derive(Default)]
pub struct Settled {
    done: bool,
    /// Items that were not finished, until the user was told.
    unfinished: usize,
}

impl Operations {
    pub fn store<T>(&self, work: impl FnOnce(&Store) -> Result<T, CoreError>) -> Result<T, &'static str> {
        match self.shared.with_store(|store| work(store)) {
            Ok(result) => result.map_err(|error| error.code()),
            Err(error) => Err(error.code()),
        }
    }

    pub fn read_history(&self, limit: usize, cancel: &Cancel) -> Result<History, &'static str> {
        if !self.settled().done {
            // Running steps look the same as cut off ones, so nothing else may work now.
            let turn = self.turns.join();
            if turn.wait(&|| cancel.is_stopped()) {
                self.settle()?;
            }
        }
        let entries = self.store(|store| journal::history(store, limit))?;
        let unfinished = std::mem::take(&mut self.settled().unfinished);
        Ok(History { entries, damaged_copy: self.shared.take_damaged_copy(), unfinished })
    }

    /// Finds out for each cut off step whether it was done. Only while it is our turn.
    pub fn settle(&self) -> Result<(), &'static str> {
        if self.settled().done {
            return Ok(());
        }
        let cut_off = self.store(journal::cut_off)?;
        // Replacing a file is several steps, and the last one is a rename. Together they are one item.
        let renames = cut_off.iter().filter(|cut| matches!(cut.step, Step::Rename { .. }));
        let renamed: HashSet<&Path> = renames.flat_map(|cut| paths(&cut.step)).collect();
        let (mut unfinished, mut never_made) = (0, HashSet::new());
        for cut in &cut_off {
            // Looking would sign in to a server only because the app was started. A copy that is not complete never
            // has the real name there, so nothing broken stays behind.
            if is_on_server(&cut.step) {
                self.store(|store| journal::mark_not_done(store, &[cut.id]))?;
                unfinished += 1;
                continue;
            }
            // A drive that is not there now is asked again at the next start.
            if !paths(&cut.step).all(look::drive_is_there) {
                continue;
            }
            let edited = if let Step::Edit { path, edits } = &cut.step {
                system::clean_up_edits(path);
                system::has_edits(path, edits)
            } else {
                false
            };
            let Ok(facts) = look::facts(&cut.step, &mut Seen::default()) else {
                unfinished += 1;
                continue;
            };
            // Without this, a file with the old name would look as if this step had made it.
            let had_nothing = cut.step.source().is_some_and(|source| never_made.contains(source));
            if edited || !had_nothing && was_done(&cut.step, &facts) {
                self.settle_done(cut)?;
            } else {
                self.store(|store| journal::mark_not_done(store, &[cut.id]))?;
                never_made.extend(cut.step.target());
                let is_last = matches!(cut.step, Step::Rename { .. });
                unfinished += usize::from(is_last || !paths(&cut.step).any(|path| renamed.contains(path)));
            }
        }
        // Not before: whether a step was done also shows in what is left in these folders.
        self.archives.remove_unfinished();
        *self.settled() = Settled { done: true, unfinished };
        self.marks_moved();
        Ok(())
    }

    fn settle_done(&self, cut: &CutOffStep) -> Result<(), &'static str> {
        if let Step::Move { to, replace: true, .. } = &cut.step {
            rescue_moved(to);
        }
        let made = cut.step.target().and_then(|path| look::look_inside(path).ok()?);
        let bin = if let Step::Recycle { path } = &cut.step { place_in_bin(path) } else { None };
        self.store(|store| journal::mark_done(store, cut.id, made, bin.as_deref()))
    }
}

fn paths(step: &Step) -> impl Iterator<Item = &Path> {
    [step.source(), step.target()].into_iter().flatten()
}

/// Where the item that was at `path` is in the Recycle Bin: the one deleted last.
fn place_in_bin(path: &Path) -> Option<ItemPath> {
    let mut newest = None;
    let listed = system::list_recycle_bin(&|| false, &mut |batch| {
        for item in batch {
            if item.original == path && newest.as_ref().is_none_or(|(deleted, _)| *deleted < item.deleted) {
                newest = Some((item.deleted, item.in_bin));
            }
        }
    });
    // Without its place the step only cannot be undone. The item itself is safe in the bin.
    listed.ok().and(newest).map(|(_, in_bin)| in_bin)
}

/// A file that replaces another waits under a temporary name such as `~12-0.tmp` until the last moment.
///
/// When a move was cut off right then, that is the only copy left. It gets a name the user can find.
fn rescue_moved(to: &Path) {
    let is_waiting = |name: &str| {
        let parts =
            name.strip_prefix('~').and_then(|name| name.strip_suffix(".tmp")).and_then(|name| name.split_once('-'));
        parts.is_some_and(|(process, index)| process.parse::<u32>().is_ok() && index.parse::<usize>().is_ok())
    };
    let Some(folder) = to.parent() else { return };
    for name in look::children(folder).unwrap_or_default() {
        if name.to_str().is_some_and(is_waiting) {
            // When it fails, the file stays where it is, complete.
            let _ = name_beside(&folder.join(&name), to);
        }
    }
}

/// Gives the file at `waiting` a free name such as "photo (2).jpg", next to `to`, and returns its new place.
pub fn name_beside(waiting: &Path, to: &Path) -> Result<ItemPath, OperationError> {
    let taken = |name: &str| look::look(&to.with_file_name(name)) != Ok(None);
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    system::rename(waiting, keep_both_name(&name, ItemKind::File, &taken).as_ref())
}
