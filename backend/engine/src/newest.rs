//! The newest files on a drive that was plugged in, such as the last photos of a camera.

use std::{
    collections::VecDeque,
    fs,
    os::windows::fs::MetadataExt,
    path::Path,
    time::{Duration, Instant, SystemTime},
};

use backend_core::items::ItemPath;
use backend_system::folders::long_path;

use crate::trees::NOT_FOR_USERS;

/// A slow drive with very many files must not be busy for long.
const MOST_ITEMS: usize = 50_000;
const LONGEST: Duration = Duration::from_secs(5);
/// Hidden files, and those of Windows.
const HIDDEN: u32 = 0x2 | 0x4;

/// Up to `count` files, the newest first. Folders near the root are looked at first, for when there is no time for all.
pub fn newest(
    root: &Path,
    count: usize,
    now: SystemTime,
    is_hidden: &dyn Fn(&Path) -> bool,
    stopped: &dyn Fn() -> bool,
) -> Vec<(ItemPath, SystemTime)> {
    let started = Instant::now();
    let mut folders = VecDeque::from([root.to_owned()]);
    let mut found: Vec<(ItemPath, SystemTime)> = Vec::new();
    let mut seen = 0;
    while let Some(folder) = folders.pop_front() {
        // A folder that cannot be read has nothing to show.
        let Some(entries) = long_path(&folder).ok().and_then(|exact| fs::read_dir(exact).ok()) else { continue };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MOST_ITEMS || started.elapsed() > LONGEST || stopped() {
                return found;
            }
            let name = entry.file_name();
            let Ok(data) = entry.metadata() else { continue };
            let is_private = data.file_attributes() & HIDDEN != 0 || name.to_string_lossy().starts_with('.');
            if is_private || data.is_symlink() || NOT_FOR_USERS.iter().any(|other| name.eq_ignore_ascii_case(other)) {
                continue;
            }
            let path = folder.join(name);
            if data.is_dir() {
                folders.push_back(path);
                continue;
            }
            // A camera with a wrong clock would stay on top for years.
            let Some(modified) = data.modified().ok().filter(|time| *time <= now) else { continue };
            let at = found.partition_point(|(_, other)| *other >= modified);
            if at < count && !is_hidden(&path) {
                found.insert(at, (path, modified));
                found.truncate(count);
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "../tests/unit/newest.rs"]
mod tests;
