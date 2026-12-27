//! Finds a visited folder from pieces of its path. What is used often and lately comes first.

use std::{
    collections::HashMap,
    path::Path,
    time::{Duration, SystemTime},
};

use crate::items::ItemPath;

/// A visit counts half as much after this long.
const HALF: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Every visited folder once, the most used first. `visits` holds each time one was opened.
pub fn rank_visited(visits: Vec<(ItemPath, SystemTime)>, now: SystemTime) -> Vec<ItemPath> {
    // Windows does not look at capital letters in paths.
    let mut folders: HashMap<String, (ItemPath, SystemTime, f64)> = HashMap::new();
    for (path, time) in visits {
        let age = now.duration_since(time).unwrap_or_default();
        let weight = 0.5_f64.powf(age.as_secs_f64() / HALF.as_secs_f64());
        let known = folders.entry(path.to_string_lossy().to_lowercase()).or_insert_with(|| (path.clone(), time, 0.));
        known.2 += weight;
        if time > known.1 {
            (known.0, known.1) = (path, time);
        }
    }
    let mut folders: Vec<_> = folders.into_values().collect();
    folders.sort_by(|one, other| other.2.total_cmp(&one.2).then_with(|| other.1.cmp(&one.1)));
    folders.into_iter().map(|(path, ..)| path).collect()
}

/// Whether all pieces are in the path in this order, and the last one in the folder's own name.
///
/// `pieces` are typed words in small letters. Without any, every folder fits.
pub fn fits(path: &Path, pieces: &[String]) -> bool {
    let Some((last, before)) = pieces.split_last() else { return true };
    let Some(name) = path.file_name().map(|name| name.to_string_lossy().to_lowercase()) else {
        // A drive has only its letter.
        return before.is_empty() && path.to_string_lossy().to_lowercase().starts_with(last.as_str());
    };
    let above = path.parent().map(|parent| parent.to_string_lossy().to_lowercase()).unwrap_or_default();
    let whole = format!("{}\\{name}", above.trim_end_matches('\\'));
    let mut from = 0;
    for piece in before {
        match whole[from..].find(piece.as_str()) {
            Some(at) => from += at + piece.len(),
            None => return false,
        }
    }
    let name_starts = whole.len() - name.len();
    whole[from.max(name_starts)..].contains(last.as_str())
}

/// The pieces of a typed text: its words, and also the parts between backslashes.
pub fn pieces(text: &str) -> Vec<String> {
    text.to_lowercase().split([' ', '\\', '/']).filter(|piece| !piece.is_empty()).map(Into::into).collect()
}

#[cfg(test)]
#[path = "../../tests/unit/navigation/visited.rs"]
mod tests;
