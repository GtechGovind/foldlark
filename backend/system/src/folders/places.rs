//! Places of Windows that are no folders on a disk: This PC, Network, Libraries and the Control Panel.

use std::path::PathBuf;

use windows::{
    Win32::{
        System::{
            Com::{CoTaskMemFree, IBindCtx},
            Environment::ExpandEnvironmentStringsW,
            SystemServices::{SFGAO_FILESYSTEM, SFGAO_FLAGS, SFGAO_FOLDER, SFGAO_STREAM},
        },
        UI::Shell::{
            BHID_EnumItems, IEnumShellItems, IShellItem, SHCreateItemFromParsingName, SIGDN,
            SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY,
        },
    },
    core::HSTRING,
};

use super::FolderError;
use crate::operations::com::on_com_thread;

/// Shown one after another. A place with more would only be a program that never ends.
const MOST: usize = 2000;

/// Something inside such a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceItem {
    /// As Windows shows it, in the language of Windows.
    pub name: String,
    /// Where it is on a disk or in the network. `None` when only Windows can open it.
    pub path: Option<PathBuf>,
    /// The name Windows knows it by, for File Explorer.
    pub address: String,
}

/// What a typed text means that is no path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Named {
    /// A folder that has a name of its own, such as `shell:Downloads` or `%TEMP%`.
    Folder(PathBuf),
    /// A place that only File Explorer can show.
    Special,
}

/// Lists what is in the place that Windows calls `address`, such as `shell:Libraries`. Sends each item when it is
/// found, because the network answers slowly. `on_item` returns false to stop.
pub fn list_place(address: &str, on_item: &mut (dyn FnMut(PlaceItem) -> bool + Send)) -> Result<(), FolderError> {
    let list = || -> windows::core::Result<()> {
        // SAFETY: this thread has COM. All values outlive their calls.
        unsafe {
            let place: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(address), None::<&IBindCtx>)?;
            let items: IEnumShellItems = place.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
            for _ in 0..MOST {
                let mut next = [None];
                // An error in the middle, such as a server that went away, ends the list with what is there.
                if items.Next(&mut next, None).is_err() {
                    break;
                }
                let [Some(item)] = next else { break };
                if let Some(item) = read(&item)
                    && !on_item(item)
                {
                    break;
                }
            }
        }
        Ok(())
    };
    on_com_thread(list)?.map_err(FolderError::from)
}

/// Finds out what `text` means to Windows. `None` when it means nothing.
pub fn named_place(text: &str) -> Option<Named> {
    let whole = expand(text);
    let find = || -> Option<Named> {
        // SAFETY: this thread has COM. All values outlive their calls.
        unsafe {
            let place: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(&whole), None::<&IBindCtx>).ok()?;
            Some(name(&place, SIGDN_FILESYSPATH).map_or(Named::Special, |path| Named::Folder(path.into())))
        }
    };
    on_com_thread(find).ok()?
}

/// Puts in what stands between two `%`, as in `%APPDATA%\Notes`.
fn expand(text: &str) -> String {
    let (text, mut room) = (HSTRING::from(text), vec![0; 32 * 1024]);
    // SAFETY: the text ends with a zero, and the buffer is passed with its length.
    let length = unsafe { ExpandEnvironmentStringsW(&text, Some(&mut room)) } as usize;
    if length == 0 || length > room.len() { text.to_string() } else { String::from_utf16_lossy(&room[..length - 1]) }
}

/// `None` for something without a name.
unsafe fn read(item: &IShellItem) -> Option<PlaceItem> {
    // SAFETY: the item is alive, and the caller has COM.
    unsafe {
        let kinds = SFGAO_FLAGS(SFGAO_FILESYSTEM.0 | SFGAO_FOLDER.0 | SFGAO_STREAM.0);
        // Some give an error and the answer all the same.
        let kinds = item.GetAttributes(kinds).unwrap_or_default();
        let is_real = kinds.contains(SFGAO_FILESYSTEM);
        // A library is a file of settings. Its folders are what the user means.
        let is_folder = kinds.contains(SFGAO_FOLDER) && !kinds.contains(SFGAO_STREAM);
        let path = if is_real && is_folder { name(item, SIGDN_FILESYSPATH) } else { None };
        let address = name(item, SIGDN_DESKTOPABSOLUTEPARSING)?;
        // Windows does not call a PC in the network a folder on a disk, but its shares can be listed.
        let path = path.or_else(|| address.starts_with(r"\\").then(|| address.clone()));
        Some(PlaceItem { name: name(item, SIGDN_NORMALDISPLAY)?, path: path.map(PathBuf::from), address })
    }
}

unsafe fn name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    // SAFETY: the text is ours after the call and is freed once.
    unsafe {
        let text = item.GetDisplayName(kind).ok()?;
        let name = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        name.filter(|name| !name.is_empty())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/folders/places.rs"]
mod tests;
