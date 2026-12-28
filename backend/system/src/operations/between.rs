//! A careful move to another drive: each original is removed only after its copy was compared and has its name.

use std::{
    fs::{self, File},
    io,
    os::windows::fs::OpenOptionsExt,
    path::Path,
};

use windows::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};

use super::{
    OperationError, Transfer,
    exact::keep,
    fast::{Found, at},
    signals::Gate,
};
use crate::drives::work_drive;

/// Whether the two places are on different drives, so that a move has to copy.
pub fn is_between_drives(item: &Transfer) -> bool {
    let (from, to) = (work_drive(&item.from), work_drive(&item.to));
    from.zip(to).is_some_and(|(from, to)| from.root != to.root)
}

/// Keeps others from writing to a file as long as the result lives. Fails when someone does so now.
pub(super) fn hold(file: &Path) -> io::Result<File> {
    File::options().read(true).share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0).open(file)
}

/// Removes a file, also when it is write protected.
pub(super) fn remove(file: &Path) -> io::Result<()> {
    let Err(error) = fs::remove_file(file) else { return Ok(()) };
    let mut rights = fs::symlink_metadata(file)?.permissions();
    if !rights.readonly() {
        return Err(error);
    }
    #[expect(clippy::permissions_set_readonly_false, reason = "on Windows this only takes the write protection off")]
    rights.set_readonly(false);
    fs::set_permissions(file, rights)?;
    fs::remove_file(file)
}

impl Found<'_> {
    /// How the folders look before anything in them changes. Only read when it is needed.
    pub(super) fn folder_dates(&self) -> Vec<Option<fs::Metadata>> {
        if !self.is_exact() {
            return Vec::new();
        }
        let look = |entry: &super::fast::Entry| fs::metadata(at(&self.paths[entry.index].0, &entry.inside)).ok();
        self.folders.iter().map(look).collect()
    }

    /// Gives the folders their dates and permissions, which only stay when nothing comes in any more.
    /// After a move it also removes the old ones, which are empty by now.
    pub(super) fn finish_folders(&mut self, before: &[Option<fs::Metadata>], gate: &Gate) {
        // Each after everything that is in it.
        for (place, data) in before.iter().enumerate().rev() {
            let (index, inside) = (self.folders[place].index, self.folders[place].inside.clone());
            let (from, to) = (at(&self.paths[index].0, &inside), at(&self.paths[index].1, &inside));
            let kept = data.as_ref().map_or(Ok(()), |data| keep(&from, &to, data, self.care.exact));
            if let Err(reason) = kept {
                self.record(index, &inside, reason);
            }
            // What failed stays in its old folder. Without a failure, someone has put something new there.
            if self.moving
                && !gate.is_stopped()
                && let Err(error) = fs::remove_dir(&from)
                && self.copied.outcomes[index].failed.is_none()
            {
                let is_full = error.kind() == io::ErrorKind::DirectoryNotEmpty;
                self.record(index, &inside, if is_full { OperationError::InUse } else { error.into() });
            }
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/between.rs"]
mod tests;
