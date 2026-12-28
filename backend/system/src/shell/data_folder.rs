//! Where a copy of the app keeps its settings, database, logs and saved pictures.

use std::{
    env,
    path::{Path, PathBuf},
};

use super::instance::{DATA, NAME};

/// A folder with this name beside the program holds everything, and then nothing in Windows changes.
const BESIDE: &str = "Foldlark data";
/// A longer name would be too long for the pipe between the copies of the app.
const MOST_LETTERS: usize = 150;

/// The data of one copy of the app, or of several that share it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataFolder {
    pub path: PathBuf,
    /// All copies with this data have the same.
    pub name: String,
    /// The app runs from a folder, with everything beside it.
    pub is_portable: bool,
}

/// The data of the program that asks. The app and its command in a terminal find the same.
///
/// Speed tests give another folder, so that they touch neither the user's data nor their running copy.
pub fn data_folder() -> DataFolder {
    if let Some(folder) = env::var_os(DATA) {
        let name = folder.to_string_lossy().replace(['\\', '/', ':'], "-");
        return DataFolder { path: folder.into(), name, is_portable: false };
    }
    if let Some(path) = env::current_exe().ok().and_then(|program| folder_beside(&program)) {
        return DataFolder { name: copy_name(&path), path, is_portable: true };
    }
    let local = env::var_os("LOCALAPPDATA").map_or_else(env::temp_dir, PathBuf::from);
    DataFolder { path: local.join(NAME), name: NAME.into(), is_portable: false }
}

fn folder_beside(program: &Path) -> Option<PathBuf> {
    program.parent().map(|parent| parent.join(BESIDE)).filter(|folder| folder.is_dir())
}

/// The same however the path is written.
fn copy_name(folder: &Path) -> String {
    let name = folder.to_string_lossy().to_lowercase().replace(['\\', '/', ':'], "-");
    let skip = name.chars().count().saturating_sub(MOST_LETTERS);
    name.chars().skip(skip).collect()
}

#[cfg(test)]
#[path = "../../tests/unit/shell/data_folder.rs"]
mod tests;
