//! What the index knows about one folder: how large its parts are, what fills it, and what is empty.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use backend_core::logs::{Job, events};

use crate::{Index, Space, Total, names, read};

/// The index is off for this folder, still reads its drive, or it is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unknown;

impl Index {
    /// What each folder directly inside `folder` holds in all. Empty when the index does not know `folder`.
    /// `None` when `stopped` said so. The names stay free for others between two folders.
    pub fn folder_sizes(&self, folder: &Path, stopped: &dyn Fn() -> bool) -> Option<Vec<(OsString, Total)>> {
        let Some((drive, below)) = self.drive_of(folder) else { return Some(Vec::new()) };
        let job = Job::start(events::INDEX_SIZES);
        let inside: Vec<OsString> = {
            let names = read(&drive.names);
            let folders = names.find(&below).into_iter().flat_map(|id| names.children(id));
            // What a link leads to is counted where it really is.
            folders.filter(|id| names.is_folder(*id) && !names.is_link(*id)).map(|id| names.block.exact(id)).collect()
        };
        let mut sizes = Vec::with_capacity(inside.len());
        for name in inside {
            if stopped() {
                return None;
            }
            let names = read(&drive.names);
            if let Some(id) = names.find(&below.join(&name)) {
                let total = names::totals::total(&names, id, false, stopped)?;
                drop(names);
                sizes.push((name, total));
            }
        }
        job.done(Some(sizes.len() as u64));
        Some(sizes)
    }

    /// What fills `folder`: the largest `most` parts and files. The error says that the index does not know the folder.
    /// `None` when `stopped` said so.
    pub fn space(&self, folder: &Path, most: usize, stopped: &dyn Fn() -> bool) -> Option<Result<Space, Unknown>> {
        let Some((drive, below)) = self.drive_of(folder) else { return Some(Err(Unknown)) };
        let names = read(&drive.names);
        let Some(id) = names.find(&below) else { return Some(Err(Unknown)) };
        names::space::space(&names, &drive.root, id, most, stopped).map(Ok)
    }

    /// The first `most` folders below `folder` that hold no file at any depth. `skip` and all in it are left alone.
    pub fn empty_folders(
        &self,
        folder: &Path,
        skip: &[PathBuf],
        most: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Option<Result<Vec<PathBuf>, Unknown>> {
        let Some((drive, below)) = self.drive_of(folder) else { return Some(Err(Unknown)) };
        let names = read(&drive.names);
        let Some(id) = names.find(&below) else { return Some(Err(Unknown)) };
        let skip = skip.iter().filter_map(|skip| names.find(skip.strip_prefix(&drive.root).ok()?));
        let skip: Vec<u32> = skip.collect();
        names::space::empty_folders(&names, &drive.root, id, &skip, most, stopped).map(Ok)
    }
}
