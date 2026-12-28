//! Looks at steps that were cut off when the app was killed, before any new work.

use std::{collections::HashSet, path::Path, sync::PoisonError};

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

use super::{History, Operations, Task, look, remote::is_on_server, seen::Seen};

/// Entries of the history that a start keeps.
const KEPT: usize = 1_000;

#[derive(Default)]
pub struct Settled {
    done: bool,
    /// Items that were not finished, until the user was told.
    unfinished: usize,
    /// The same, as work that can go on.
    cut_off: Vec<Task>,
}

impl Operations {
    pub fn store<T>(&self, work: impl FnOnce(&Store) -> Result<T, CoreError>) -> Result<T, &'static str> {
        match self.shared.with_store(|store| work(store)) {
            Ok(result) => result.map_err(|error| error.code()),
            Err(error) => Err(error.code()),
        }
    }

    pub fn read_history(&self, limit: usize) -> Result<History, &'static str> {
        self.settle()?;
        let entries = self.store(|store| journal::history(store, limit))?;
        let (unfinished, cut_off) = {
            let mut settled = self.settled();
            (std::mem::take(&mut settled.unfinished), std::mem::take(&mut settled.cut_off))
        };
        Ok(History { entries, damaged_copy: self.shared.take_damaged_copy(), unfinished, cut_off })
    }

    /// Finds out for each cut off step whether it was done, once after a start.
    ///
    /// Steps that run look the same as cut off ones, so every job calls this before its first step. When another
    /// copy of the app is there, they may be its own, and the next start looks at them.
    pub fn settle(&self) -> Result<(), &'static str> {
        let _one_at_a_time = self.settling.lock().unwrap_or_else(PoisonError::into_inner);
        if self.settled().done {
            return Ok(());
        }
        let settled = self.shared.when_alone(|| self.settle_all()).transpose()?;
        *self.settled() = settled.unwrap_or(Settled { done: true, ..Settled::default() });
        self.marks_moved();
        Ok(())
    }

    fn settle_all(&self) -> Result<Settled, &'static str> {
        let cut_off = self.store(journal::cut_off)?;
        // Replacing a file is several steps, and the last one is a rename. Together they are one item.
        let renames = cut_off.iter().filter(|cut| matches!(cut.step, Step::Rename { .. }));
        let renamed: HashSet<&Path> = renames.flat_map(|cut| paths(&cut.step)).collect();
        let (mut unfinished, mut never_made) = (0, HashSet::new());
        let (mut to_copy, mut to_move) = (Vec::new(), Vec::new());
        for cut in &cut_off {
            let is_whole = !paths(&cut.step).any(|path| renamed.contains(path));
            // Looking would sign in to a server only because the app was started. A copy that is not complete never
            // has the real name there, so nothing broken stays behind.
            if is_on_server(&cut.step) {
                self.store(|store| journal::mark_not_done(store, &[cut.id]))?;
                unfinished += 1;
                match &cut.step {
                    Step::Copy { from, to, .. } if is_whole => to_copy.push((from.clone(), to.clone())),
                    Step::Move { from, to, .. } if is_whole => to_move.push((from.clone(), to.clone())),
                    _ => {}
                }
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
                unfinished += usize::from(is_last || is_whole);
                match &cut.step {
                    Step::Copy { from, to, .. } if is_whole && facts.source.is_some() => {
                        to_copy.push((from.clone(), to.clone()));
                    }
                    Step::Move { from, to, .. } if is_whole && facts.source.is_some() => {
                        to_move.push((from.clone(), to.clone()));
                    }
                    _ => {}
                }
            }
        }
        // Not before: whether a step was done also shows in what is left in these folders.
        self.archives.remove_unfinished();
        let tasks = [(to_copy, false), (to_move, true)].into_iter().filter(|(items, _)| !items.is_empty());
        let cut_off = tasks.map(|(items, moving)| Task::Again { items, moving }).collect();
        // An older entry is more than anyone takes back. When this fails, the next start tries again.
        let _ = self.store(|store| journal::shorten(store, KEPT));
        Ok(Settled { done: true, unfinished, cut_off })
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
