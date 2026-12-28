//! Shared folders in the network.

use std::slice;

use windows::{
    Win32::{
        NetworkManagement::NetManagement::{MAX_PREFERRED_LENGTH, NetApiBufferFree},
        Storage::FileSystem::{NetShareEnum, SHARE_INFO_1, STYPE_DISKTREE, STYPE_MASK, STYPE_SPECIAL},
    },
    core::HSTRING,
};

use crate::shell::registry::Key;

/// The PCs that have a network drive here, such as `nas`. Asks only what Windows noted, not the network.
pub fn mapped_computers() -> Vec<String> {
    let user = Key::of_user();
    let letters = user.open("Network").ok().flatten().map(|key| key.names()).unwrap_or_default();
    let share = |letter: &String| user.read(&format!(r"Network\{letter}"), "RemotePath").ok()??.as_text();
    let mut computers: Vec<String> =
        letters.iter().filter_map(share).filter_map(|share| computer(&share).map(Into::into)).collect();
    computers.sort_by_key(|name| name.to_lowercase());
    computers.dedup_by(|one, other| one.eq_ignore_ascii_case(other));
    computers
}

/// The `nas` of `\\nas\photos`.
fn computer(share: &str) -> Option<&str> {
    share.strip_prefix(r"\\")?.split('\\').next().filter(|name| !name.is_empty())
}

/// The shared folders of a PC, without the hidden ones. Waits for the network, which can take long.
///
/// Empty when the PC does not answer or does not say.
pub fn shares_of(computer: &str) -> Vec<String> {
    let mut first = std::ptr::null_mut();
    let (mut count, mut total) = (0, 0);
    let computer = HSTRING::from(format!(r"\\{computer}"));
    // SAFETY: the name and the numbers outlive the call. Windows makes the list, which is freed below.
    let result = unsafe { NetShareEnum(&computer, 1, &mut first, MAX_PREFERRED_LENGTH, &mut count, &mut total, None) };
    if first.is_null() {
        return Vec::new();
    }
    let mut names = Vec::new();
    if result == 0 {
        // SAFETY: Windows gave `count` entries of this kind, aligned for them.
        let shares = unsafe { slice::from_raw_parts(first.cast::<SHARE_INFO_1>(), count as usize) };
        for share in shares {
            let is_folder = share.shi1_type.0 & STYPE_MASK.0 == STYPE_DISKTREE.0;
            // SAFETY: each name is text that ends with a zero, inside the same list.
            let name = unsafe { share.shi1_netname.to_string() }.unwrap_or_default();
            if is_folder && share.shi1_type.0 & STYPE_SPECIAL.0 == 0 && !name.ends_with('$') && !name.is_empty() {
                names.push(name);
            }
        }
    }
    // SAFETY: made by the call above and not used after this.
    unsafe { NetApiBufferFree(Some(first.cast())) };
    names
}

#[cfg(test)]
#[path = "../../tests/unit/network/shares.rs"]
mod tests;
