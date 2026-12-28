//! Which add-ons come with the cloud service that keeps the files of a menu in step. Its own entries, such as a share link
//! or the versions of a file, belong beside what the app has for files of cloud services.

use std::path::{Path, PathBuf};

use backend_system::{
    folders::expand,
    network::{CloudService, cloud_service, is_in},
    shell::registry::Key,
};
use plugin_api::shell::Target;
use windows::core::GUID;

use crate::add_ons::braces;

/// The service for these files. A folder may be the one of the service itself, so the files are asked about.
pub fn service(target: &Target) -> Option<CloudService> {
    cloud_service(target.items.first().unwrap_or(&target.folder)).filter(|_| !target.is_drop)
}

/// Whether the file or folder of an add-on lies with the program of the service.
pub fn is_from(service: &CloudService, place: &Path) -> bool {
    // A package has its programs somewhere inside.
    service.program.as_ref().is_some_and(|program| is_in(place, program) || is_in(program, place))
}

/// The file with the code of a class, as far as the registry says it.
pub fn file_of(class: &GUID, classes: &Key) -> Option<PathBuf> {
    let file = |kind| classes.text(&format!(r"CLSID\{}\{kind}", braces(class)), "").filter(|file| !file.is_empty());
    let file = expand(&file("InprocServer32").or_else(|| file("LocalServer32"))?);
    // What may stand behind a quoted name is for the program.
    let file = file.strip_prefix('"').and_then(|rest| rest.split('"').next()).unwrap_or(&file);
    Some(file.into())
}

#[cfg(test)]
#[path = "../tests/unit/cloud.rs"]
mod tests;
