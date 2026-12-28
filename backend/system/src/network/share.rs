//! What a PC in the network shares, and which paths lead over the network.

use std::path::{Component, Path, Prefix};

use backend_core::{
    items::{Item, ItemKind},
    navigation::server_name,
};
use windows::{
    Win32::{
        Foundation::{NO_ERROR, WIN32_ERROR},
        NetworkManagement::NetManagement::{MAX_PREFERRED_LENGTH, NetApiBufferFree},
        Storage::FileSystem::{GetDriveTypeW, NetShareEnum, SHARE_INFO_1, STYPE_DISKTREE, STYPE_MASK, STYPE_SPECIAL},
    },
    core::HSTRING,
};

use crate::folders::FolderError;

/// What `GetDriveTypeW` says about a drive with a letter that is a network folder.
const REMOTE: u32 = 4;

/// Whether `path` leads to another PC, by its name or through a drive letter. Asks no other PC.
pub fn is_far(path: &Path) -> bool {
    if server_name(path).is_some() {
        return true;
    }
    let Some(Component::Prefix(prefix)) = path.components().next() else { return false };
    match prefix.kind() {
        Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            let root = HSTRING::from(format!(r"{}:\", char::from(letter)));
            // SAFETY: the text lives until the call returns.
            unsafe { GetDriveTypeW(&root) == REMOTE }
        }
        _ => false,
    }
}

/// The folders that `server` shares, as items. May wait long for a PC that does not answer.
pub(crate) fn shares(server: &str) -> Result<Vec<Item>, FolderError> {
    let server = HSTRING::from(format!(r"\\{server}"));
    let (mut list, mut count, mut total) = (std::ptr::null_mut(), 0, 0);
    // SAFETY: the pointers are to values that outlive the call. Windows makes the list.
    let result = unsafe { NetShareEnum(&server, 1, &mut list, MAX_PREFERRED_LENGTH, &mut count, &mut total, None) };
    if list.is_null() || WIN32_ERROR(result) != NO_ERROR {
        // An empty list needs no memory.
        let failed = WIN32_ERROR(result) != NO_ERROR;
        return if failed { Err(WIN32_ERROR(result).into()) } else { Ok(Vec::new()) };
    }
    // SAFETY: Windows made `count` entries of this level, and they live until they are freed below.
    let entries = unsafe { std::slice::from_raw_parts(list.cast::<SHARE_INFO_1>(), count as usize) };
    let items = entries.iter().filter(|entry| {
        // Printers, and what only administrators use, such as `C$`.
        entry.shi1_type.0 & STYPE_MASK.0 == STYPE_DISKTREE.0 && entry.shi1_type.0 & STYPE_SPECIAL.0 == 0
    });
    // SAFETY: each name ends with a zero inside the list.
    let names = items.filter_map(|entry| unsafe { entry.shi1_netname.to_string() }.ok());
    // Those with a `$` at the end are hidden.
    let items = names.filter(|name| !name.is_empty() && !name.ends_with('$')).map(folder).collect();
    // SAFETY: frees the list once, after its last use.
    unsafe { NetApiBufferFree(Some(list.cast())) };
    Ok(items)
}

/// The names of these folders. Empty when the PC does not answer or does not say. May wait long as well.
pub fn shares_of(server: &str) -> Vec<String> {
    shares(server).unwrap_or_default().into_iter().map(|item| item.name).collect()
}

fn folder(name: String) -> Item {
    Item { name, kind: ItemKind::Folder, size: 0, modified: None, hidden: false, system: false, cloud_only: false }
}

#[cfg(test)]
#[path = "../../tests/unit/network/share.rs"]
mod tests;
