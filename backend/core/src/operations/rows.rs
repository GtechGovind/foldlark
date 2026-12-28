//! How a step looks as a row of the journal.

use super::{LinkKind, Stamp, Step};
use crate::items::{ItemKind, ItemPath};
use rusqlite::Row;
use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// The name a kind of step has in the database.
pub fn step_name(step: &Step) -> &'static str {
    match step {
        Step::Copy { replace: false, .. } => "copy",
        Step::Copy { replace: true, .. } => "copy_over",
        Step::Move { replace: false, .. } => "move",
        Step::Move { replace: true, .. } => "move_over",
        Step::Rename { .. } => "rename",
        Step::New { kind: ItemKind::File, .. } => "new_file",
        Step::New { kind: ItemKind::Folder, .. } => "new_folder",
        Step::Link { kind, .. } => match kind {
            LinkKind::Shortcut => "link_shortcut",
            LinkKind::Symbolic => "link_symbolic",
            LinkKind::Junction => "link_junction",
            LinkKind::Hard => "link_hard",
        },
        Step::Recycle { .. } => "recycle",
        Step::Unpack { .. } => "unpack",
        Step::Restore { .. } => "restore",
        Step::Delete { .. } => "delete",
        Step::Edit { .. } => "edit",
    }
}

/// What the column target holds. An edit has no second path, so its changes are there, as JSON.
pub fn target_bytes(step: &Step) -> rusqlite::Result<Option<Vec<u8>>> {
    match step {
        Step::Edit { edits, .. } => {
            let bytes = serde_json::to_vec(edits);
            bytes.map(Some).map_err(|error| rusqlite::Error::ToSqlConversionFailure(error.into()))
        }
        step => Ok(step.target().map(to_bytes)),
    }
}

/// Reads the columns kind, source and target, starting at `first`.
pub fn read_step(row: &Row, first: usize) -> rusqlite::Result<Step> {
    let source = || read_path(row, first + 1);
    let target = || read_path(row, first + 2);
    let name: String = row.get(first)?;
    Ok(match name.as_str() {
        "copy" | "copy_over" => Step::Copy { from: source()?, to: target()?, replace: name == "copy_over" },
        "move" | "move_over" => Step::Move { from: source()?, to: target()?, replace: name == "move_over" },
        "rename" => Step::Rename { from: source()?, to: target()? },
        "new_file" => Step::New { path: target()?, kind: ItemKind::File },
        "new_folder" => Step::New { path: target()?, kind: ItemKind::Folder },
        "link_shortcut" => Step::Link { from: source()?, to: target()?, kind: LinkKind::Shortcut },
        "link_symbolic" => Step::Link { from: source()?, to: target()?, kind: LinkKind::Symbolic },
        "link_junction" => Step::Link { from: source()?, to: target()?, kind: LinkKind::Junction },
        "link_hard" => Step::Link { from: source()?, to: target()?, kind: LinkKind::Hard },
        "recycle" => Step::Recycle { path: source()? },
        "unpack" => Step::Unpack { from: source()?, to: target()? },
        "restore" => Step::Restore { bin: source()?, to: target()? },
        "delete" => Step::Delete { path: source()? },
        "edit" => {
            let bytes: Vec<u8> = row.get(first + 2)?;
            let edits = serde_json::from_slice(&bytes).map_err(|_| rusqlite::Error::InvalidQuery)?;
            Step::Edit { path: source()?, edits }
        }
        _ => return Err(rusqlite::Error::InvalidQuery),
    })
}

/// Reads the columns made_folder, made_size and made_modified, starting at `first`.
pub fn read_stamp(row: &Row, first: usize) -> rusqlite::Result<Option<Stamp>> {
    let Some(folder) = row.get::<_, Option<bool>>(first)? else {
        return Ok(None);
    };
    let size: i64 = row.get(first + 1)?;
    Ok(Some(Stamp {
        kind: if folder { ItemKind::Folder } else { ItemKind::File },
        size: size.unsigned_abs(),
        modified: row.get::<_, Option<i64>>(first + 2)?.map(from_nanos),
    }))
}

/// Paths are saved as UTF-16 bytes, because a Windows name need not be valid text.
pub fn to_bytes(path: &Path) -> Vec<u8> {
    path.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect()
}

/// Reads a path saved with [`to_bytes`].
pub fn read_path(row: &Row, column: usize) -> rusqlite::Result<ItemPath> {
    let bytes: Vec<u8> = row.get(column)?;
    let units: Vec<u16> = bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    Ok(OsString::from_wide(&units).into())
}

/// Nanoseconds since 1970, negative before it.
pub fn to_nanos(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_nanos()).unwrap_or(i64::MAX),
        Err(before) => i64::try_from(before.duration().as_nanos()).map_or(i64::MIN, |nanos| -nanos),
    }
}

/// The date that [`to_nanos`] saved.
pub fn from_nanos(nanos: i64) -> SystemTime {
    let distance = Duration::from_nanos(nanos.unsigned_abs());
    // Every i64 is a date that Windows can hold, or it falls back to 1970.
    let time = if nanos < 0 { UNIX_EPOCH.checked_sub(distance) } else { UNIX_EPOCH.checked_add(distance) };
    time.unwrap_or(UNIX_EPOCH)
}
