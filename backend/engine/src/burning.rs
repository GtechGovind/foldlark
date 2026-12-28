//! Writes files on a disc, with the window that Windows has for it.
//!
//! [`crate::operations::Task::Burn`] collects them first.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use backend_system::{
    drives::{burn_folder, can_burn, open_burner},
    shell::ShellError,
};

use crate::{Running, drives::Drives};

/// Windows puts this in many folders by itself.
const NOTE_OF_WINDOWS: &str = "desktop.ini";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Burning {
    /// Other files wait in `folder` for the disc too, and would be written with these. Nothing was opened.
    HasOthers { folder: PathBuf, names: Vec<String> },
    /// A short fixed reason.
    Failed(&'static str),
}

impl Drives {
    /// Sends once whether there is a burner with a disc that takes files.
    pub fn can_burn(&self) -> io::Result<Running<bool>> {
        Running::start("burner", |events, _| _ = events.send(can_burn()))
    }

    /// Opens Windows' window for the files that wait for the disc. Only that window writes, after the user says so.
    /// Sends nothing when all went well. With `everything`, files other than `items` are fine too.
    pub fn burn(&self, items: Vec<PathBuf>, everything: bool) -> io::Result<Running<Burning>> {
        Running::start("burn", move |events, _| {
            let news = burn_folder().and_then(|folder| {
                let names = if everything { Vec::new() } else { others(&folder, &items)? };
                if names.is_empty() {
                    open_now().map(|()| None)
                } else {
                    Ok(Some(Burning::HasOthers { folder, names }))
                }
            });
            match news {
                Ok(None) | Err(ShellError::Cancelled) => {}
                Ok(Some(news)) => _ = events.send(news),
                Err(error) => _ = events.send(Burning::Failed(error.code())),
            }
        })
    }
}

/// The names in `folder` that belong to none of `items`. A disc cannot be unwritten, so nothing may slip in.
fn others(folder: &Path, items: &[PathBuf]) -> Result<Vec<String>, ShellError> {
    let lower = |name: &OsStr| name.to_string_lossy().to_lowercase();
    let wanted: Vec<_> = items.iter().filter_map(|item| item.file_name()).map(lower).collect();
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        let name = entry?.file_name();
        if lower(&name) != NOTE_OF_WINDOWS && !wanted.contains(&lower(&name)) {
            names.push(name.to_string_lossy().into_owned());
        }
    }
    Ok(names)
}

/// Tests must never open the window of Windows.
fn open_now() -> Result<(), ShellError> {
    if cfg!(test) { Err(ShellError::Failed) } else { open_burner() }
}

#[cfg(test)]
#[path = "../tests/unit/burning.rs"]
mod tests;
