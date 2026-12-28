//! The folders inside a folder, wherever it is: on a drive, in an archive or on a server.

use std::{
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

use backend_core::{
    items::{Item, ItemKind, SortOrder, sort_items},
    navigation::is_remote,
};
use backend_system::{
    folders::{FolderError, long_path},
    operations::OperationError,
    shell::rules::Drives as ClosedDrives,
};

use crate::{Cancel, archives::Archives, remote::places};

/// A menu with more folders than this is of no use to anyone.
pub(super) const MOST_FOLDERS: usize = 200;
const HIDDEN: u32 = 0x2;
/// Also set on links to folders, which `is_dir` leaves out.
const DIRECTORY: u32 = 0x10;

/// The folders inside a folder, sorted by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inside {
    pub folders: Vec<PathBuf>,
    /// There are more than the ones here.
    pub has_more: bool,
}

fn code(error: io::Error) -> &'static str {
    FolderError::from(error).code()
}

/// Only as many as a menu can show.
pub(crate) fn first_folders_in(
    folder: &Path,
    show_hidden: bool,
    archives: &Archives,
    cancel: &Cancel,
) -> Result<Option<Inside>, &'static str> {
    folders_in(MOST_FOLDERS, folder, show_hidden, archives, cancel)
}

/// Wherever the folder is. `None` when it was cancelled.
pub(super) fn folders_in(
    most: usize,
    folder: &Path,
    show_hidden: bool,
    archives: &Archives,
    cancel: &Cancel,
) -> Result<Option<Inside>, &'static str> {
    if archives.split(folder).is_some() {
        let (mut items, _) = archives.list(folder, &|| cancel.is_stopped())?;
        items.retain(|item| item.kind == ItemKind::Folder);
        let paths: Vec<_> = items.iter().map(|item| folder.join(&item.name)).collect();
        return Ok(first_folders(most, &items, &paths, cancel));
    }
    if is_remote(folder) {
        return remote_folders_in(most, folder, show_hidden, cancel);
    }
    if ClosedDrives::closed().have(folder) {
        return Err(FolderError::AccessDenied.code());
    }
    let mut items = Vec::new();
    let mut paths = Vec::new();
    for entry in fs::read_dir(long_path(folder).map_err(|error| error.code())?).map_err(code)? {
        if cancel.is_stopped() {
            return Ok(None);
        }
        let entry = entry.map_err(code)?;
        // Windows gives these together with the name, so no other call to the disk is made.
        let Ok(data) = entry.metadata() else { continue };
        let hidden = data.file_attributes() & HIDDEN != 0;
        if data.file_attributes() & DIRECTORY != 0 && (show_hidden || !hidden) {
            let name = entry.file_name();
            paths.push(folder.join(&name));
            items.push(Item {
                name: name.to_string_lossy().into_owned(),
                kind: ItemKind::Folder,
                size: 0,
                modified: None,
                hidden,
                system: false,
                cloud_only: false,
            });
        }
    }
    Ok(first_folders(most, &items, &paths, cancel))
}

fn remote_folders_in(
    most: usize,
    folder: &Path,
    show_hidden: bool,
    cancel: &Cancel,
) -> Result<Option<Inside>, &'static str> {
    let mut items = Vec::new();
    let is_wanted = |item: &Item| item.kind == ItemKind::Folder && (show_hidden || !item.hidden);
    let mut take = |entries: Vec<_>| items.extend(entries.into_iter().map(places::item).filter(is_wanted));
    match places::list(folder, &|| cancel.is_stopped(), &mut take) {
        Err(OperationError::Cancelled) => return Ok(None),
        other => other.map_err(|error| error.code())?,
    }
    let paths: Vec<_> = items.iter().map(|item| folder.join(&item.name)).collect();
    Ok(first_folders(most, &items, &paths, cancel))
}

fn first_folders(most: usize, items: &[Item], paths: &[PathBuf], cancel: &Cancel) -> Option<Inside> {
    let sorted = sort_items(items, SortOrder::default(), &|| cancel.is_stopped())?;
    Some(Inside {
        folders: sorted.iter().take(most).map(|at| paths[*at].clone()).collect(),
        has_more: sorted.len() > most,
    })
}
