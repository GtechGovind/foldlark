//! Changes what is known about a file. All edits of one file are done, or none.

use std::path::Path;

use backend_core::operations::edits::{Edit, Field, ON};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_COMPRESSED, FILE_ATTRIBUTE_ENCRYPTED, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY,
};

use super::{OperationError, safely};
use crate::{
    folders::{
        attribute, folder_icon, library_folders, set_attribute, set_compressed, set_encrypted, set_folder_icon,
        set_library_folders,
    },
    media::{MediaError, read_details, write_details},
    security::{mark, set_mark},
    shell::{ShortcutPart, read_shortcut, write_shortcut},
};

/// The value of one field now.
pub fn read_field(path: &Path, field: &Field) -> Result<Option<String>, OperationError> {
    let on = |attributes| Ok(attribute(path, attributes)?.then(|| ON.to_owned()));
    match field {
        Field::Detail(name) => match read_details(path, &[name]) {
            Ok(details) => Ok(details.into_iter().next().and_then(|detail| detail.value)),
            Err(MediaError::NotFound) => Err(OperationError::NotFound),
            Err(MediaError::AccessDenied) => Err(OperationError::AccessDenied),
            Err(MediaError::InUse) => Err(OperationError::InUse),
            Err(MediaError::CloudOnly) => Err(OperationError::CloudUnavailable),
            Err(_) => Err(OperationError::NotKept),
        },
        Field::ReadOnly => on(FILE_ATTRIBUTE_READONLY),
        Field::Hidden => on(FILE_ATTRIBUTE_HIDDEN),
        Field::Compressed => on(FILE_ATTRIBUTE_COMPRESSED),
        Field::Encrypted => on(FILE_ATTRIBUTE_ENCRYPTED),
        Field::Origin => Ok(mark(path)?),
        Field::FolderIcon => folder_icon(path),
        Field::LibraryFolders => library_folders(path),
        field => shortcut_part(field).map_or(Err(OperationError::Failed), |part| read_shortcut(path, part)),
    }
}

/// Whether the file is as `edits` want it. For an edit that was cut off by a crash.
pub fn has_edits(path: &Path, edits: &[Edit]) -> bool {
    edits.iter().all(|edit| {
        read_field(path, &edit.field).is_ok_and(|now| edit.field.is_same(now.as_deref(), edit.after.as_deref()))
    })
}

/// Gives every field its new value. When one does not work, the ones before it get their old value back.
pub fn apply_edits(path: &Path, edits: &[Edit]) -> Result<(), OperationError> {
    let mut edits: Vec<&Edit> = edits.iter().collect();
    // Nothing can be changed while a file is read-only.
    edits.sort_by_key(|edit| match (&edit.field, &edit.after) {
        (Field::ReadOnly, None) => 0,
        // One of the two must be off before the other goes on.
        (Field::Compressed | Field::Encrypted, None) => 1,
        (Field::ReadOnly, Some(_)) => 3,
        _ => 2,
    });
    let (details, others): (Vec<&Edit>, Vec<&Edit>) =
        edits.into_iter().partition(|edit| matches!(edit.field, Field::Detail(_)));
    let first = others.iter().take_while(|edit| edit.after.is_none() && edit.field == Field::ReadOnly).count();
    let mut done: Vec<&Edit> = Vec::new();
    let result = (|| {
        for edit in &others[..first] {
            write(path, &edit.field, edit.after.as_deref())?;
            done.push(edit);
        }
        write_all_details(path, &details, |edit| edit.after.as_deref())?;
        done.extend(&details);
        for edit in &others[first..] {
            write(path, &edit.field, edit.after.as_deref())?;
            done.push(edit);
        }
        Ok(())
    })();
    if result.is_err() {
        // What cannot go back stays changed. The user hears of the failure either way.
        for edit in done.iter().rev().filter(|edit| !matches!(edit.field, Field::Detail(_))) {
            let _ = write(path, &edit.field, edit.before.as_deref());
        }
        if done.len() > first {
            let _ = write_all_details(path, &details, |edit| edit.before.as_deref());
        }
    }
    result
}

/// Removes what a crash left behind, or puts it back.
pub fn clean_up_edits(path: &Path) {
    safely::clean_up(path);
}

fn write_all_details<'a>(
    path: &Path,
    details: &[&'a Edit],
    value: impl Fn(&'a Edit) -> Option<&'a str>,
) -> Result<(), OperationError> {
    let named = |edit: &&'a Edit| match &edit.field {
        Field::Detail(name) => Some((name.as_str(), value(edit))),
        _ => None,
    };
    let details: Vec<_> = details.iter().filter_map(named).collect();
    if details.is_empty() { Ok(()) } else { write_details(path, &details) }
}

fn write(path: &Path, field: &Field, value: Option<&str>) -> Result<(), OperationError> {
    let is_on = value.is_some();
    match field {
        Field::Detail(name) => write_details(path, &[(name, value)]),
        Field::ReadOnly => set_attribute(path, FILE_ATTRIBUTE_READONLY, is_on),
        Field::Hidden => set_attribute(path, FILE_ATTRIBUTE_HIDDEN, is_on),
        Field::Compressed => set_compressed(path, is_on).map_err(|error| read_only_or(path, error)),
        Field::Encrypted => set_encrypted(path, is_on).map_err(|error| read_only_or(path, error)),
        Field::Origin => set_mark(path, value).map_err(|error| read_only_or(path, error.into())),
        Field::FolderIcon => set_folder_icon(path, value),
        Field::LibraryFolders => set_library_folders(path, value),
        field => shortcut_part(field).map_or(Err(OperationError::Failed), |part| write_shortcut(path, part, value)),
    }
}

/// Windows says "no access" for a read-only file too, but the user can do something about that one.
fn read_only_or(path: &Path, error: OperationError) -> OperationError {
    let is_read_only = attribute(path, FILE_ATTRIBUTE_READONLY).unwrap_or(false);
    if error == OperationError::AccessDenied && is_read_only { OperationError::ReadOnly } else { error }
}

fn shortcut_part(field: &Field) -> Option<ShortcutPart> {
    Some(match field {
        Field::ShortcutTarget => ShortcutPart::Target,
        Field::ShortcutArguments => ShortcutPart::Arguments,
        Field::ShortcutFolder => ShortcutPart::Folder,
        Field::ShortcutComment => ShortcutPart::Comment,
        _ => return None,
    })
}

#[cfg(test)]
#[path = "../../tests/unit/operations/edits.rs"]
mod tests;
