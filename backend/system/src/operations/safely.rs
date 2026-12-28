//! Changes a file without a moment in which its content could be lost.

use std::{
    fs::{self, File, Metadata, OpenOptions},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Foundation::{ERROR_UNABLE_TO_MOVE_REPLACEMENT_2, HANDLE},
        Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_TEMPORARY,
            FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, GetFileInformationByHandle, REPLACE_FILE_FLAGS, ReplaceFileW,
            SetFileAttributesW,
        },
    },
    core::HSTRING,
};

use super::OperationError;
use crate::folders::{is_only_in_cloud, long_path};

/// Lets `change` work on a complete copy. Only when it is finished, the copy and the original change places.
///
/// On an error the file is as it was.
pub(crate) fn change_safely(
    path: &Path,
    change: &dyn Fn(&Path) -> Result<(), OperationError>,
) -> Result<(), OperationError> {
    let before = check_can_replace(path)?;
    let path = &long_path(path).map_err(|_| OperationError::BadName)?;
    let new = beside(path, NEW);
    let old = beside(path, OLD);
    // Something with these names is not from us, or the only good copy after a crash.
    if [&new, &old].iter().any(|place| place.symlink_metadata().is_ok()) {
        return Err(OperationError::AlreadyExists);
    }
    let result = fs::copy(path, &new).map_err(OperationError::from).and_then(|_| {
        set_attributes(&new, FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_TEMPORARY)?;
        change(&new)?;
        // The data must be on the disk before the original goes.
        OpenOptions::new().write(true).open(&new)?.sync_all()?;
        set_attributes(&new, FILE_FLAGS_AND_ATTRIBUTES(before.file_attributes()))?;
        // Someone may have saved the original while the copy was made.
        let now = check_can_replace(path)?;
        if (now.len(), now.last_write_time()) != (before.len(), before.last_write_time()) {
            return Err(OperationError::InUse);
        }
        swap(path, &new, &old)
    });
    if result.is_err() {
        // When it stays, it is a hidden copy that harms nobody.
        let _ = fs::remove_file(&new);
    }
    result
}

/// Clears up after a crash in [`change_safely`]. The original is there, or comes back.
pub(crate) fn clean_up(path: &Path) {
    let Ok(path) = long_path(path) else { return };
    let (new, old) = (beside(&path, NEW), beside(&path, OLD));
    if path.symlink_metadata().is_err() && old.exists() {
        // When it fails the file waits under the other name, complete.
        let _ = fs::rename(&old, &path);
        return;
    }
    let ours = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_TEMPORARY;
    if new.symlink_metadata().is_ok_and(|data| data.file_attributes() & ours.0 == ours.0) {
        let _ = fs::remove_file(new);
    }
}

const NEW: &str = ".undofold-new";
const OLD: &str = ".undofold-old";

/// The ending stays, because it tells Windows what kind of file it is.
fn beside(path: &Path, mark: &str) -> PathBuf {
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(mark);
    if let Some(ending) = path.extension() {
        name.push(".");
        name.push(ending);
    }
    path.with_file_name(name)
}

/// How a file looks that another one can take the place of, without anything else changing.
fn check_can_replace(path: &Path) -> Result<Metadata, OperationError> {
    // Nobody may write to it now, or that work would be lost.
    let file = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(long_path_of(path)?)?;
    let data = file.metadata()?;
    let attributes = data.file_attributes();
    if attributes & FILE_ATTRIBUTE_READONLY.0 != 0 {
        return Err(OperationError::ReadOnly);
    }
    if names_of(&file)? > 1 || path.symlink_metadata()?.is_symlink() {
        return Err(OperationError::SeveralNames);
    }
    if is_only_in_cloud(data.file_attributes()) {
        return Err(OperationError::CloudUnavailable);
    }
    Ok(data)
}

fn long_path_of(path: &Path) -> Result<PathBuf, OperationError> {
    long_path(path).map_err(|_| OperationError::BadName)
}

fn names_of(file: &File) -> Result<u32, OperationError> {
    let mut facts = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the file is open, and `facts` outlives the call.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut facts) }?;
    Ok(facts.nNumberOfLinks)
}

fn set_attributes(path: &Path, attributes: FILE_FLAGS_AND_ATTRIBUTES) -> Result<(), OperationError> {
    // SAFETY: the text lives through the call.
    Ok(unsafe { SetFileAttributesW(&HSTRING::from(path), attributes) }?)
}

/// Puts `new` in the place of `path`, which keeps its rights, streams and first date.
fn swap(path: &Path, new: &Path, old: &Path) -> Result<(), OperationError> {
    let [to, from, backup] = [path, new, old].map(HSTRING::from);
    // SAFETY: the texts live through the call.
    let replaced = unsafe { ReplaceFileW(&to, &from, &backup, REPLACE_FILE_FLAGS(0), None, None) };
    if let Err(error) = replaced {
        if error.code() == ERROR_UNABLE_TO_MOVE_REPLACEMENT_2.to_hresult() {
            // Only in this case the original has the other name by now.
            fs::rename(old, path)?;
        }
        return Err(error.into());
    }
    // When it stays, it is only a second copy. The new file is in its place.
    let _ = fs::remove_file(old);
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/operations/safely.rs"]
mod tests;
