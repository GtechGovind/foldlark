//! The folders of cloud services, as they told Windows when they were installed.
//!
//! Every provider puts its folder into the list of File Explorer in the same way, so none is named here.

use std::{
    collections::HashSet,
    io,
    path::{Path, PathBuf},
};

use crate::{
    folders::expand,
    shell::registry::Key,
    signal::{Signal, wait_any},
};

const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Desktop\NameSpace";
const CLASSES: &str = r"Software\Classes\CLSID";

/// The folder of one account of a cloud service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudRoot {
    /// Such as "OneDrive - Personal".
    pub name: String,
    pub folder: PathBuf,
}

/// The folders of all services that are set up now, by name.
pub fn cloud_roots() -> Vec<CloudRoot> {
    roots_in(LIST, CLASSES)
}

/// Calls `changed` now and each time a service comes or goes, until `stop` is set.
pub fn watch_cloud_roots(stop: &Signal, changed: &mut dyn FnMut(Vec<CloudRoot>)) -> io::Result<()> {
    let key = Key::of_user().open(LIST)?.ok_or(io::ErrorKind::NotFound)?;
    loop {
        let news = Signal::new()?;
        let asked = key.tell_changes(&news);
        // Asked before looking, so that nothing is missed in between.
        changed(cloud_roots());
        asked?;
        if wait_any(&[stop.handle(), news.handle()], None) != Some(1) {
            return Ok(());
        }
    }
}

fn roots_in(list: &str, classes: &str) -> Vec<CloudRoot> {
    let Ok(Some(key)) = Key::of_user().open(list) else { return Vec::new() };
    let mut roots: Vec<CloudRoot> = key.names().iter().filter_map(|id| root(&format!(r"{classes}\{id}"))).collect();
    roots.sort_by_key(|root| root.name.to_lowercase());
    // Some services leave the entry of an old version behind.
    let mut seen = HashSet::new();
    roots.retain(|root| seen.insert(root.folder.to_string_lossy().to_lowercase()));
    roots
}

fn root(class: &str) -> Option<CloudRoot> {
    // What the user hid in the list of File Explorer stays hidden here.
    let user = Key::of_user();
    if user.number(class, "System.IsPinnedToNameSpaceTree") == Some(0) {
        return None;
    }
    let folder = PathBuf::from(expand(&user.text(&format!(r"{class}\Instance\InitPropertyBag"), "TargetFolderPath")?));
    // Only the text is looked at, because a drive that sleeps would make everybody wait.
    let is_full = folder.is_absolute() && folder.parent() != Some(Path::new(""));
    let name = user.text(class, "").filter(|name| !name.is_empty());
    let name = name.or_else(|| Some(folder.file_name()?.to_string_lossy().into_owned()))?;
    is_full.then_some(CloudRoot { name, folder })
}

#[cfg(test)]
#[path = "../../tests/unit/network/cloud_roots.rs"]
mod tests;
