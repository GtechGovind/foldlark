//! Which of many paths Git ignores, for the search.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Instant,
};

use plugin_api::git::Part;

use crate::{
    state::Kind,
    status::{BEAT, Place, place},
    store::Problem,
};

/// Says it for each path in turn. A path outside of any repository is not ignored.
pub fn ignored(
    paths: &[PathBuf],
    send: &dyn Fn(Part) -> bool,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<bool>, Problem> {
    let mut folders: HashMap<&Path, Option<Place>> = HashMap::new();
    let mut answers = Vec::with_capacity(paths.len());
    let mut heard = Instant::now();
    for path in paths {
        if heard.elapsed() >= BEAT {
            send(Part::Busy);
            heard = Instant::now();
        }
        if stopped() {
            return Err("stopped");
        }
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            answers.push(false);
            continue;
        };
        let place = folders.entry(folder).or_insert_with(|| place(folder).ok());
        answers.push(place.as_ref().is_some_and(|place| is_ignored(place, &name.to_string_lossy(), path)));
    }
    Ok(answers)
}

fn is_ignored(place: &Place, name: &str, path: &Path) -> bool {
    // The folder itself is ignored, and so is everything inside.
    let Some(folder) = &place.folder else { return true };
    match folder.known(&place.index).find(name) {
        Some(Kind::File(_) | Kind::Folder(_) | Kind::Repository(_) | Kind::LeftOut(_)) => false,
        None => folder.ignores(name, path.is_dir()),
    }
}
