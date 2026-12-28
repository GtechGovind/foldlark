//! What a task will read and change, so that the queue knows who must wait for whom.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use backend_core::{items::ItemPath, navigation::split_remote, operations::queue::Claims};
use backend_system::drives::{Speed, work_drive};

use super::{
    AdminTask, Layout, Task,
    camera::{Import, Source},
    look,
};
use crate::archives::{Archives, stem};

/// Asks the drives, so only from a worker thread.
pub fn claims(task: &Task, archives: &Archives) -> Claims {
    let known = Known(archives);
    match task {
        Task::Copy { items, to } => known.bring(items, &new_paths(items, to), false),
        Task::Move { items, to } => known.bring(items, &new_paths(items, to), true),
        Task::Again { items, moving } | Task::Admin(AdminTask::Carry { items, moving }) => {
            known.bring_each(items, *moving)
        }
        Task::Sort(items) => known.bring_each(items, true),
        Task::Rename { item, name } => known.change(&[item.clone(), item.with_file_name(name)]),
        Task::RenameMany(items) => known.change(
            &items.iter().flat_map(|(item, name)| [item.clone(), item.with_file_name(name)]).collect::<Vec<_>>(),
        ),
        Task::New { inside, name, .. }
        | Task::Save { inside, name, .. }
        | Task::Admin(AdminTask::New { inside, name, .. }) => known.change(&[inside.join(name)]),
        Task::NewFrom { inside, name, template } => known.change(&[inside.join(format!("{name}{}", template.ending))]),
        Task::Link { items, to, .. } => {
            let (items, new) = (known.all(items), known.all(&new_paths(items, to)));
            Claims::new(paths(&items), paths(&new), Vec::new())
        }
        Task::Nest { folder, names } => {
            let named = names.first().map(|name| folder.with_file_name(name));
            known.change(&std::iter::once(folder.clone()).chain(named).collect::<Vec<_>>())
        }
        Task::Gather { items, name } => {
            let folder = items.first().and_then(|item| item.parent()).map(|folder| folder.join(name));
            known.change(&items.iter().cloned().chain(folder).collect::<Vec<_>>())
        }
        Task::Delete { items, .. }
        | Task::Edit { items, .. }
        | Task::Pictures { items, .. }
        | Task::Admin(AdminTask::Delete(items)) => known.change(items).with_drives(slow_drives(items.first())),
        Task::DeleteCopies { copies, .. } => {
            let stays: Vec<_> = copies.iter().map(|(stays, _)| stays.clone()).collect();
            let go: Vec<_> = copies.iter().flat_map(|(_, go)| go.clone()).collect();
            // Both are read, to compare them once more.
            known.bring(&stays, &go, false)
        }
        Task::Sync { folders, .. } => {
            known.bring(std::slice::from_ref(&folders.left.0), std::slice::from_ref(&folders.right.0), true)
        }
        // The names of the new files beside it are not known yet.
        Task::Split { item, .. } | Task::Join(item) => {
            let folder: Vec<_> = item.parent().map(Path::to_owned).into_iter().collect();
            known.bring(std::slice::from_ref(item), &folder, false)
        }
        Task::Admin(AdminTask::TakeOwnership(path)) => known.change(std::slice::from_ref(path)),
        Task::Admin(AdminTask::GiveBack(taken)) => known.change(std::slice::from_ref(&taken.path)),
        Task::Extract { archives, to, layout } => {
            let into: Vec<_> = match layout {
                Layout::Folder => archives.iter().map(|archive| to.join(stem(archive))).collect(),
                // What is in them is not known yet.
                Layout::Here | Layout::Smart => vec![to.clone()],
            };
            known.bring(archives, &into, false)
        }
        Task::Pack { items, to, .. } => known.bring(items, std::slice::from_ref(to), false),
        Task::Test(items) | Task::Fetch { items, .. } => known.bring(items, &[], false),
        // Which folders inside get photos is known only once the camera is read.
        Task::Import(Import { from: Source::Card(card), to, .. }) => {
            known.bring(std::slice::from_ref(card), std::slice::from_ref(to), false)
        }
        Task::Import(Import { from: Source::Phone(_), to, .. }) => known.bring(&[], std::slice::from_ref(to), false),
        // One after another, because all collect in the same folder.
        Task::Burn(items) => {
            known.bring(items, &backend_system::drives::burn_folder().into_iter().collect::<Vec<_>>(), false)
        }
        // It gets a copy of its own.
        Task::Open(_) => Claims::default(),
        // The bin has no path that a user knows, and what an undo touches is known only when it is its turn.
        Task::Restore(_) | Task::EmptyRecycleBin(_) | Task::Undo(_) | Task::Redo(_) | Task::ForgetHistory => {
            Claims::everything()
        }
    }
}

struct Known<'a>(&'a Archives);

impl Known<'_> {
    fn bring(&self, from: &[ItemPath], to: &[ItemPath], moving: bool) -> Claims {
        let drives = slow_drives([from.first(), to.first()].into_iter().flatten());
        let (from, to) = (self.all(from), self.all(to));
        if moving {
            Claims::new([], paths(&from).chain(paths(&to)), drives)
        } else {
            Claims::new(paths(&from), paths(&to), drives)
        }
    }

    fn bring_each(&self, items: &[(ItemPath, ItemPath)], moving: bool) -> Claims {
        let (from, to): (Vec<_>, Vec<_>) = items.iter().cloned().unzip();
        self.bring(&from, &to, moving)
    }

    /// Only names change, so no drive is kept busy. But an archive is written anew for that.
    fn change(&self, items: &[ItemPath]) -> Claims {
        let real = self.all(items);
        let is_packed = items.first().is_some_and(|item| self.0.is_inside(item));
        let drives = if is_packed { slow_drives(items.first()) } else { Vec::new() };
        Claims::new([], paths(&real), drives)
    }

    /// The items by their real paths. Of what is in an archive, that is the archive: it is read and written as one.
    fn all(&self, items: &[ItemPath]) -> Vec<ItemPath> {
        let mut archives: HashMap<&Path, Option<ItemPath>> = HashMap::new();
        let mut places = Vec::with_capacity(items.len());
        for item in items {
            let folder = item.parent().unwrap_or(item);
            let archive = archives.entry(folder).or_insert_with(|| self.0.split(folder).map(|archive| archive.file));
            places.push(archive.as_ref().unwrap_or(item).clone());
        }
        look::all_real(&places)
    }
}

fn new_paths(items: &[ItemPath], folder: &Path) -> Vec<ItemPath> {
    items.iter().filter_map(|item| Some(folder.join(item.file_name()?))).collect()
}

fn paths(items: &[ItemPath]) -> impl Iterator<Item = &Path> {
    items.iter().map(PathBuf::as_path)
}

/// One place of each folder is enough: chosen items lie beside each other. A server is like a slow drive.
fn slow_drives<'a>(places: impl IntoIterator<Item = &'a ItemPath>) -> Vec<String> {
    let name = |place: &ItemPath| match split_remote(place) {
        Some((server, _)) => Some(format!(r"\\.\@{server}")),
        None => {
            let drive = work_drive(place).filter(|drive| drive.speed != Speed::Fast)?;
            Some(drive.root.to_string_lossy().into_owned())
        }
    };
    places.into_iter().filter_map(name).collect()
}

#[cfg(test)]
#[path = "../../tests/unit/operations/claims.rs"]
mod tests;
