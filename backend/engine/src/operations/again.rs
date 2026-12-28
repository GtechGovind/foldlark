//! Tasks for the items that did not work.

use backend_core::items::ItemPath;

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
        Task::Move { .. } | Task::Sort(_) => pairs(true),
        Task::Again { moving, .. } => pairs(*moving),
        Task::RenameMany(_) => {
            let new_name = |(path, to): (_, ItemPath)| Some((path, to.file_name()?.to_str()?.to_owned()));
            let again = failures.iter().filter_map(|failure| Some((failure.path.clone(), failure.to.clone()?)));
            let items: Vec<_> = again.filter_map(new_name).collect();
            (!items.is_empty()).then_some(Task::RenameMany(items))
        }
        Task::Pictures { change, replace, .. } => {
            Some(Task::Pictures { items: paths()?, change: *change, replace: *replace })
        }
        Task::Delete { forever, .. } => Some(Task::Delete { items: paths()?, forever: *forever, ask: false }),
        Task::Restore(_) => Some(Task::Restore(paths()?)),
        other => Some(other.clone()),
    }
}

/// Deletes for good what the Recycle Bin could not take. It asks first.
pub fn delete_for_good(failures: &[Failure]) -> Option<Task> {
    let refused = failures.iter().filter(|failure| failure.code == NO_BIN);
    let items: Vec<_> = refused.map(|failure| failure.path.clone()).collect();
    (!items.is_empty()).then_some(Task::Delete { items, forever: true, ask: false })
}

const NO_BIN: &str = "no_recycle_bin";
