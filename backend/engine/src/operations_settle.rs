//! Looks at steps that were cut off when the app was killed, before any new work.

use std::path::Path;

use backend_core::{
    items::ItemPath,
    operations::{
        OperationError as CoreError, Step,
        journal::{self, CutOffStep},
        names::keep_both_name,
        undo::was_done,
    },
    store::Store,
};
use backend_system::operations::list_recycle_bin;

use super::{History, Operations, look};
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
        let mut unfinished = 0;
        for cut in self.store(journal::cut_off)? {
            // A drive that is not there now is asked again at the next start.
            let paths = [cut.step.source(), cut.step.target()];
            if paths.into_iter().flatten().all(look::drive_is_there) {
                unfinished += usize::from(!self.settle_step(&cut)?);
            }
        }
        *self.settled() = Settled { done: true, unfinished };
        Ok(())
    }

    /// False when something may be left half done.
    fn settle_step(&self, cut: &CutOffStep) -> Result<bool, &'static str> {
        let Ok(facts) = look::facts(&cut.step) else { return Ok(false) };
        if !was_done(&cut.step, &facts) {
            self.store(|store| journal::mark_not_done(store, &[cut.id]))?;
            let started = facts.source.is_some() && facts.target.is_some();
            return Ok(!(started && matches!(cut.step, Step::Copy { .. } | Step::Move { .. })));
        }
        if let Step::Move { to, replace: true, .. } = &cut.step {
            rescue_moved(to);
        }
        let made = cut.step.target().and_then(|path| look::look_inside(path).ok()?);
        let bin = if let Step::Recycle { path } = &cut.step { place_in_bin(path) } else { None };
        self.store(|store| journal::mark_done(store, cut.id, made, bin.as_deref()))?;
        Ok(true)
    }
}

/// Where the item that was at `path` is in the Recycle Bin: the one deleted last.
fn place_in_bin(path: &Path) -> Option<ItemPath> {
    let mut newest = None;
    let listed = list_recycle_bin(&|| false, &mut |batch| {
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
            let taken = |name: &str| look::look(&folder.join(name)) != Ok(None);
            let old = to.file_name().unwrap_or_default().to_string_lossy();
            let free = keep_both_name(&old, backend_core::items::ItemKind::File, &taken);
            // When it fails, the file stays where it is, complete.
            let _ = backend_system::operations::rename(&folder.join(&name), free.as_ref());
        }
    }
}
