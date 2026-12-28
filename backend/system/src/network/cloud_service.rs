//! Which cloud service keeps a folder in step, and where its program is.
//!
//! Every service writes that down for Windows in the same way, so none is named here.

use std::{
    env,
    path::{Path, PathBuf},
};

use crate::{folders::expand, shell::registry::Key};

/// One key for each account of each service.
const LIST: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudService {
    pub root: PathBuf,
    /// The folder with its program. `None` when nothing says where that is.
    pub program: Option<PathBuf>,
}

/// The service that keeps `path` in step. Only the registry is read, so nothing is downloaded and nobody waits.
pub fn cloud_service(path: &Path) -> Option<CloudService> {
    let list = Key::of_machine().open(LIST).ok()??;
    let mut services = Vec::new();
    for id in list.names() {
        let roots = format!(r"{id}\UserSyncRoots");
        let Ok(Some(users)) = list.open(&roots) else { continue };
        let program = list.text(&id, "IconResource").and_then(|icon| program_folder(&icon));
        for root in users.value_names().iter().filter_map(|user| list.text(&roots, user)) {
            services.push(CloudService { root: root.into(), program: program.clone() });
        }
    }
    closest(services, path)
}

/// One service may keep a folder inside the folder of another.
fn closest(services: Vec<CloudService>, path: &Path) -> Option<CloudService> {
    let holds = |service: &CloudService| service.root.is_absolute() && is_in(path, &service.root);
    services.into_iter().filter(holds).max_by_key(|service| service.root.components().count())
}

/// The folder of the program that has this icon, such as `C:\Program Files\Drive\Drive.exe,-5`. `None` for an icon of
/// Windows, and for a folder that holds many programs.
fn program_folder(icon: &str) -> Option<PathBuf> {
    let file = icon.rsplit_once(',').map_or(icon, |(file, _)| file);
    let folder = PathBuf::from(expand(file.trim().trim_matches('"'))).parent()?.to_path_buf();
    let is_of_windows = env::var_os("SystemRoot").is_none_or(|windows| is_in(&folder, Path::new(&windows)));
    // The drive, its first slash, "Program Files" and the folder of the program.
    (folder.is_absolute() && folder.components().count() > 3 && !is_of_windows).then_some(folder)
}

/// Whether `path` is `folder` or something in it. Capital letters do not matter to Windows.
pub fn is_in(path: &Path, folder: &Path) -> bool {
    let small = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    small(path).starts_with(small(folder))
}

#[cfg(test)]
#[path = "../../tests/unit/network/cloud_service.rs"]
mod tests;
