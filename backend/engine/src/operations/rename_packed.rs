//! Gives many items of one archive new names.

use std::{collections::HashMap, path::Path};

use backend_core::operations::rename_many::NewName;
use plugin_api::archives::Changes;

use super::work::Worker;
use crate::archives::{Place, contents};

impl Worker<'_> {
    /// All names change together, so the archive is written once and undo brings all old names back.
    pub fn rename_many_packed(&mut self, items: &[NewName]) -> Result<(), &'static str> {
        let mut archive: Option<Place> = None;
        let mut names: HashMap<String, &str> = HashMap::new();
        let mut folders: HashMap<&Path, String> = HashMap::new();
        for (item, name) in items {
            let folder = item.parent().unwrap_or(item);
            if !folders.contains_key(folder) {
                let (place, _) = self.changeable(folder)?;
                if archive.as_ref().is_some_and(|archive| archive.file != place.file) {
                    return Err("several_archives");
                }
                folders.insert(folder, place.inside.clone());
                archive.get_or_insert(place);
            }
            let old = item.file_name().unwrap_or_default().to_string_lossy();
            if old != name.as_str() {
                names.insert(contents::inside(&folders[folder], &old), name);
            }
        }
        match archive.filter(|_| !names.is_empty()) {
            Some(archive) => {
                self.change(&archive, &Changes { rename: renamed(&names), ..Changes::default() }).map(drop)
            }
            None => Ok(()),
        }
    }
}

/// The old and new place of each item in an archive, by its old place and its new name.
///
/// A folder around an item may get a new name too. Deeper items come first, because the first line that fits counts.
fn renamed(names: &HashMap<String, &str>) -> Vec<(String, String)> {
    let new = |from: &String| {
        let mut to = Vec::new();
        for (end, _) in from.match_indices('/').chain([(from.len(), "")]) {
            let own = from[..end].rsplit('/').next().unwrap_or_default();
            to.push(names.get(&from[..end]).copied().unwrap_or(own));
        }
        to.join("/")
    };
    let mut all: Vec<_> = names.keys().map(|from| (from.clone(), new(from))).collect();
    all.sort_by_cached_key(|(from, _)| (std::cmp::Reverse(from.matches('/').count()), from.clone()));
    all
}
