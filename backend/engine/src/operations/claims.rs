//! What a task will read and change, so that the queue knows who must wait for whom.

use std::path::{Path, PathBuf};

use backend_core::{items::ItemPath, operations::queue::Claims};
use backend_system::drives::{Speed, work_drive};

use super::{Task, look};

/// Asks the drives, so only from a worker thread.
pub fn claims(task: &Task) -> Claims {
    match task {
        Task::Copy { items, to } => bring(items, &new_paths(items, to), false),
        Task::Move { items, to } => bring(items, &new_paths(items, to), true),
        Task::Again { items, moving } => {
            let (from, to): (Vec<_>, Vec<_>) = items.iter().cloned().unzip();
            bring(&from, &look::all_real(&to), *moving)
        }
        // Only names change, so no drive is kept busy.
        Task::Rename { item, name } => {
            let item = look::real(item);
            Claims::new([], [item.as_path(), &item.with_file_name(name)], Vec::new())
        }
        Task::New { inside, name, .. } | Task::Save { inside, name, .. } => {
            Claims::new([], [look::real(inside).join(name).as_path()], Vec::new())
        }
        Task::Link { items, to, .. } => {
            let (items, new) = (look::all_real(items), new_paths(items, to));
            Claims::new(paths(&items), paths(&new), Vec::new())
        }
        Task::Gather { items, name } => {
            let folder = items.first().and_then(|item| item.parent()).map(|folder| look::real(folder).join(name));
            let items = look::all_real(items);
            Claims::new([], paths(&items).chain(folder.as_deref()), Vec::new())
        }
        Task::Delete { items, .. } => {
            let items = look::all_real(items);
            Claims::new([], paths(&items), slow_drives(items.first().map(PathBuf::as_path)))
        }
        // The bin has no path that a user knows, and what an undo touches is known only when it is its turn.
        Task::Restore(_) | Task::EmptyRecycleBin(_) | Task::Undo(_) | Task::Redo(_) | Task::ForgetHistory => {
            Claims::everything()
        }
    }
}

fn bring(from: &[ItemPath], to: &[ItemPath], moving: bool) -> Claims {
    let from = look::all_real(from);
    let drives = slow_drives([from.first(), to.first()].into_iter().flatten().map(PathBuf::as_path));
    if moving {
        Claims::new([], paths(&from).chain(paths(to)), drives)
    } else {
        Claims::new(paths(&from), paths(to), drives)
    }
}

fn new_paths(items: &[ItemPath], folder: &Path) -> Vec<ItemPath> {
    let folder = look::real(folder);
    items.iter().filter_map(|item| Some(folder.join(item.file_name()?))).collect()
}

fn paths(items: &[ItemPath]) -> impl Iterator<Item = &Path> {
    items.iter().map(PathBuf::as_path)
}

/// One place of each folder is enough: chosen items lie beside each other.
fn slow_drives<'a>(places: impl IntoIterator<Item = &'a Path>) -> Vec<String> {
    let drives = places.into_iter().filter_map(work_drive).filter(|drive| drive.speed != Speed::Fast);
    drives.map(|drive| drive.root.to_string_lossy().into_owned()).collect()
}

#[cfg(test)]
#[path = "../../tests/unit/operations/claims.rs"]
mod tests;
