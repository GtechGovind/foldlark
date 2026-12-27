//! Which files to look at: names, kinds and places, before any file is opened.

use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use backend_core::{
    items::{Item, ItemKind},
    search::{Words, rank, small_letter},
};
use backend_index::Found;
use backend_system::folders::long_path;

/// Whether `path` is `folder` or somewhere below it. Capitals make no difference to Windows.
pub fn is_within(path: &Path, folder: &Path) -> bool {
    let mut parts = path.components();
    folder.components().all(|own| {
        parts.next().is_some_and(|part| {
            let (part, own) = (part.as_os_str(), own.as_os_str());
            part == own
                || part.to_string_lossy().chars().map(small_letter).eq(own.to_string_lossy().chars().map(small_letter))
        })
    })
}

/// Seconds since 1970, or zero when unknown.
pub fn seconds(time: Option<SystemTime>) -> u32 {
    let since = time.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    since.map_or(0, |since| u32::try_from(since.as_secs()).unwrap_or(u32::MAX))
}

pub fn now() -> u32 {
    seconds(Some(SystemTime::now()))
}

/// The item as a result, when its name, kind, size and date fit.
pub fn as_found(folder: &Path, item: Item, words: &Words, now: u32) -> Option<Found> {
    let small: String = item.name.chars().map(small_letter).collect();
    let (place, modified) = (words.place(small.as_bytes())?, seconds(item.modified));
    let is_folder = item.kind == ItemKind::Folder;
    if words.filter().is_some_and(|filter| !filter.fits(small.as_bytes(), is_folder, item.size, modified, now)) {
        return None;
    }
    let depth = u8::try_from(folder.components().count()).unwrap_or(u8::MAX);
    Some(Found { path: folder.join(&item.name), item, rank: rank(place, modified, depth, now) })
}

/// The file at `path` as it is now. `None` when it is gone, a folder, or not on this PC.
pub fn look_at(path: &Path) -> Option<Item> {
    let data = fs::symlink_metadata(long_path(path).ok()?).ok().filter(fs::Metadata::is_file)?;
    Some(Item {
        name: path.file_name()?.to_str()?.into(),
        kind: ItemKind::File,
        size: data.len(),
        modified: data.modified().ok(),
        hidden: false,
        system: false,
        // Opening it tells.
        cloud_only: false,
    })
}

#[cfg(test)]
#[path = "../tests/unit/places.rs"]
mod tests;
