//! Tasks for the items that did not work.

use super::{AdminTask, Failure, Task, work};
use backend_core::items::ItemPath;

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
        Task::Move { .. } => pairs(true),
        Task::Again { moving, .. } => pairs(*moving),
        Task::Delete { forever, .. } => Some(Task::Delete { items: paths()?, forever: *forever, ask: false }),
        Task::DeleteCopies { copies, forever } => {
            let paths = paths()?;
            let failed = |(stays, gone): &(ItemPath, Vec<ItemPath>)| {
                let gone: Vec<_> = gone.iter().filter(|path| paths.contains(path)).cloned().collect();
                (!gone.is_empty()).then(|| (stays.clone(), gone))
            };
            let copies = copies.iter().filter_map(failed).collect();
            Some(Task::DeleteCopies { copies, forever: *forever })
        }
        Task::Extract { archives, to, layout } => {
            // A whole archive that could not be read, or else single files out of one.
            let whole = |failure: &Failure| archives.contains(&failure.path);
            let again: Vec<_> =
                failures.iter().filter(|failed| whole(failed)).map(|failed| failed.path.clone()).collect();
            if again.is_empty() {
                return pairs(false);
            }
            Some(Task::Extract { archives: again, to: to.clone(), layout: *layout })
        }
        Task::Edit { changes, inside, .. } => {
            Some(Task::Edit { items: paths()?, changes: changes.clone(), inside: *inside })
        }
        Task::Restore(_) => Some(Task::Restore(paths()?)),
        // Only a new look tells what is right now.
        Task::Sync { .. } => None,
        Task::Admin(AdminTask::Carry { moving, .. }) => match pairs(*moving)? {
            Task::Again { items, moving } => Some(Task::Admin(AdminTask::Carry { items, moving })),
            _ => None,
        },
        Task::Admin(AdminTask::Delete(_)) => Some(Task::Admin(AdminTask::Delete(paths()?))),
        // Half of it has other rights now, and the note says how to give them back.
        Task::Admin(AdminTask::TakeOwnership(_)) if !failures.is_empty() => None,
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
