//! Windows' own names for places, such as `shell:Startup`, and the folders behind them.

use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};

use windows::{
    Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH},
    },
    core::HSTRING,
};

use super::registry::Key;
use crate::operations::on_com_thread;

const PLACE: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\FolderDescriptions";

/// All `shell:` names that Windows knows, by name.
pub fn special_names() -> Vec<String> {
    let machine = Key::of_machine();
    let name = |id: &String| machine.read(&format!(r"{PLACE}\{id}"), "Name").ok()??.as_text();
    let mut names: Vec<String> = machine
        .open(PLACE)
        .ok()
        .flatten()
        .map(|key| key.names())
        .unwrap_or_default()
        .iter()
        .filter_map(name)
        .map(|name| format!("shell:{name}"))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}

/// What is behind one of Windows' names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Special {
    Folder(PathBuf),
    /// A place without a folder, such as the Control Panel.
    Other,
}

/// The place behind a `shell:` name. `None` when Windows does not know it.
pub fn special_place(name: &str) -> Option<Special> {
    let name = HSTRING::from(name);
    on_com_thread(|| {
        // SAFETY: the name outlives the call.
        let item: IShellItem = unsafe { SHCreateItemFromParsingName(&name, None) }.ok()?;
        // SAFETY: the text is made by Windows, copied, and then freed once.
        unsafe {
            let Ok(path) = item.GetDisplayName(SIGDN_FILESYSPATH) else { return Some(Special::Other) };
            let folder = PathBuf::from(OsString::from_wide(path.as_wide()));
            CoTaskMemFree(Some(path.0.cast()));
            Some(Special::Folder(folder))
        }
    })
    .ok()?
}

#[cfg(test)]
#[path = "../../tests/unit/shell/names.rs"]
mod tests;
