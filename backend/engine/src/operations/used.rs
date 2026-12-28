//! Which drives the waiting and running work uses, so that none is ejected meanwhile.

use std::{
    path::{Component, Path, PathBuf, Prefix},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
};

use super::{
    AdminTask, Operations, Task,
    camera::{Import, Source},
};
use crate::Cancel;

/// Letters of drives, one for each task that uses them.
#[derive(Clone, Default)]
pub struct Used(Arc<(Mutex<Vec<u8>>, Condvar)>);

/// Drives in use until this is dropped.
pub struct Using {
    used: Used,
    letters: Vec<u8>,
}

impl Used {
    fn lock(&self) -> MutexGuard<'_, Vec<u8>> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wake(&self) {
        // Under the lock, or one that has just looked and is about to sleep would miss it.
        let _letters = self.lock();
        self.0.1.notify_all();
    }
}

impl Operations {
    /// Whether a task that was started reads or writes on the drive at `root`.
    pub fn uses(&self, root: &Path) -> bool {
        letter(root).is_some_and(|letter| self.used.lock().contains(&letter))
    }

    /// Sleeps until no task uses the drive at `root`, and calls `waits` before when one does. False when the job was
    /// stopped first. Call it once in a job.
    pub(crate) fn wait_until_free(&self, root: &Path, cancel: &Cancel, waits: impl FnOnce()) -> bool {
        let Some(letter) = letter(root).filter(|_| self.uses(root)) else { return true };
        waits();
        let used = self.used.clone();
        cancel.on_stop(move || used.wake());
        let mut letters = self.used.lock();
        while !cancel.is_stopped() && letters.contains(&letter) {
            letters = self.used.0.1.wait(letters).unwrap_or_else(PoisonError::into_inner);
        }
        !cancel.is_stopped()
    }

    pub(crate) fn use_drives(&self, task: &Task) -> Using {
        let mut letters: Vec<u8> = paths(task).into_iter().filter_map(|path| letter(path)).collect();
        letters.sort_unstable();
        letters.dedup();
        self.used.lock().extend(&letters);
        Using { used: self.used.clone(), letters }
    }
}

impl Drop for Using {
    fn drop(&mut self) {
        let mut used = self.used.lock();
        for letter in &self.letters {
            if let Some(at) = used.iter().position(|used| used == letter) {
                used.swap_remove(at);
            }
        }
        self.used.0.1.notify_all();
    }
}

/// What the task says itself. Undo and the Recycle Bin name no places, and while they work, Windows keeps the drive.
fn paths(task: &Task) -> Vec<&PathBuf> {
    match task {
        Task::Copy { items, to }
        | Task::Move { items, to }
        | Task::Link { items, to, .. }
        | Task::Pack { items, to, .. } => items.iter().chain([to]).collect(),
        Task::Import(Import { from: Source::Card(card), to, .. }) => vec![card, to],
        Task::Import(Import { to, .. }) => vec![to],
        Task::Extract { archives, to, .. } => archives.iter().chain([to]).collect(),
        Task::Again { items, .. } | Task::Sort(items) | Task::Admin(AdminTask::Carry { items, .. }) => {
            items.iter().flat_map(|(from, to)| [from, to]).collect()
        }
        Task::Sync { folders, .. } => vec![&folders.left.0, &folders.right.0],
        Task::DeleteCopies { copies, .. } => {
            copies.iter().flat_map(|(kept, copies)| std::iter::once(kept).chain(copies)).collect()
        }
        Task::RenameMany(items) => items.iter().map(|(item, _)| item).collect(),
        Task::Rename { item, .. } | Task::Split { item, .. } | Task::Join(item) => vec![item],
        Task::Nest { folder, .. } => vec![folder],
        Task::Admin(AdminTask::TakeOwnership(item)) => vec![item],
        Task::Admin(AdminTask::GiveBack(taken)) => vec![&taken.path],
        Task::Admin(AdminTask::New { inside, .. }) => vec![inside],
        Task::New { inside, .. } | Task::NewFrom { inside, .. } | Task::Save { inside, .. } => vec![inside],
        Task::Delete { items, .. }
        | Task::Edit { items, .. }
        | Task::Fetch { items, .. }
        | Task::Gather { items, .. }
        | Task::Pictures { items, .. }
        | Task::Admin(AdminTask::Delete(items))
        | Task::Restore(items)
        | Task::Open(items)
        | Task::Test(items)
        | Task::Burn(items) => items.iter().collect(),
        Task::EmptyRecycleBin(drive) => drive.iter().collect(),
        Task::Undo(_) | Task::Redo(_) | Task::ForgetHistory => Vec::new(),
    }
}

fn letter(path: &Path) -> Option<u8> {
    match path.components().next()? {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => Some(letter.to_ascii_uppercase()),
            _ => None,
        },
        _ => None,
    }
}
