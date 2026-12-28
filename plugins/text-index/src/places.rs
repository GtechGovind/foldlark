//! Which files to look at: names, kinds and places, before any file is opened.

use std::{
    fs,
    path::{Component, Path},
    time::{SystemTime, UNIX_EPOCH},
};

use backend_core::{
    items::{Item, ItemKind},
    search::{Words, is_of_system, rank, small_letter},
};
use backend_index::Found;
use backend_system::folders::long_path;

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
    let is_aside = item.hidden || is_of_windows(folder);
    let depth = u8::try_from(folder.components().count()).unwrap_or(u8::MAX);
    Some(Found { path: folder.join(&item.name), item, rank: rank(place, modified, depth, now, is_aside) })
}

/// Whether the folder is among the files of Windows or of programs.
fn is_of_windows(folder: &Path) -> bool {
    let top = folder.components().find_map(|part| match part {
        Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
        _ => None,
    });
    top.is_some_and(|name| is_of_system(name.as_bytes()))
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
