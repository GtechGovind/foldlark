//! Tasks for the items that did not work.

use std::thread;

use backend_system::operations::remove_partials;

use super::{Failure, Task, work};

/// `task` once more, for the items that failed. `None` when trying again cannot help.
pub fn retry(task: &Task, failures: &[Failure]) -> Option<Task> {
    let pairs = |moving| {
        let again = failures.iter().filter(|failure| failure.code != work::KEPT_BOTH);
        let items: Vec<_> = again.filter_map(|failure| Some((failure.path.clone(), failure.to.clone()?))).collect();
        (!items.is_empty()).then_some(Task::Again { items, moving })
    };
    let paths = || {
        let again = failures.iter().filter(|failure| failure.code != NO_BIN);
        let items: Vec<_> = again.map(|failure| failure.path.clone()).collect();
        (!items.is_empty()).then_some(items)
    };
    match task {
        Task::Copy { .. } => pairs(false),
        // Its folder is there by now.
        Task::Move { .. } | Task::Gather { .. } => pairs(true),
        Task::Link { to, kind, .. } => Some(Task::Link { items: paths()?, to: to.clone(), kind: *kind }),
        Task::Again { moving, .. } => pairs(*moving),
        Task::Delete { forever, .. } => Some(Task::Delete { items: paths()?, forever: *forever, ask: false }),
        Task::Restore(_) => Some(Task::Restore(paths()?)),
        other => Some(other.clone()),
    }
}

impl Task {
    /// How many items the user chose for it.
    pub fn count(&self) -> usize {
        match self {
            Self::Copy { items, .. }
            | Self::Move { items, .. }
            | Self::Link { items, .. }
            | Self::Gather { items, .. }
            | Self::Delete { items, .. } => items.len(),
            Self::Again { items, .. } => items.len(),
            Self::Restore(items) => items.len(),
            _ => 1,
        }
    }
}

/// The user does not want to go on with `task`, so what is there of half copied files goes away.
pub fn leave(task: &Task) {
    let places: Vec<_> = match task {
        Task::Copy { items, to } => items.iter().filter_map(|item| Some(to.join(item.file_name()?))).collect(),
        Task::Again { items, .. } => items.iter().map(|(_, to)| to.clone()).collect(),
        _ => return,
    };
    // Without a thread they stay, with a name that says they are not complete.
    let _ = thread::Builder::new()
        .name("clean up".into())
        .spawn(move || places.iter().for_each(|place| remove_partials(place)));
}

/// Deletes for good what the Recycle Bin could not take. It asks first.
pub fn delete_for_good(failures: &[Failure]) -> Option<Task> {
    let refused = failures.iter().filter(|failure| failure.code == NO_BIN);
    let items: Vec<_> = refused.map(|failure| failure.path.clone()).collect();
    (!items.is_empty()).then_some(Task::Delete { items, forever: true, ask: false })
}

const NO_BIN: &str = "no_recycle_bin";
