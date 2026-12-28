//! What a folder holds in all, added up from the names when somebody asks. Nothing is kept for it.

use std::collections::HashSet;

use crate::{
    drive::list::{CLOSED, CLOUD_ONLY},
    names::{LINKED, Names},
};

/// Entries between two looks at `stopped`.
const STEP: u32 = 4096;

/// Everything below one folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Total {
    /// Bytes of all files. A file with several names counts once.
    pub bytes: u64,
    pub files: u64,
    /// Something in it could not be read, so there is more.
    pub is_partial: bool,
}

/// Adds up everything below `folder`. `None` when `stopped` said so.
/// With `on_disk`, files that are only in the cloud take no room.
pub fn total(names: &Names, folder: u32, on_disk: bool, stopped: &dyn Fn() -> bool) -> Option<Total> {
    walk(names, folder, on_disk, stopped, &mut |_, _| {})
}

/// Like [`total`], and shows each file that counts to `on_file` with its size.
pub fn walk(
    names: &Names,
    folder: u32,
    on_disk: bool,
    stopped: &dyn Fn() -> bool,
    on_file: &mut dyn FnMut(u32, u64),
) -> Option<Total> {
    let mut total = Total { is_partial: is_partial(names, folder), ..Total::default() };
    let mut seen = HashSet::new();
    let (mut waiting, mut steps) = (vec![folder], 0_u32);
    while let Some(folder) = waiting.pop() {
        for id in names.children(folder) {
            steps = steps.wrapping_add(1);
            if steps.is_multiple_of(STEP) && stopped() {
                return None;
            }
            if names.is_folder(id) {
                total.is_partial |= is_partial(names, id);
                waiting.push(id);
                continue;
            }
            let is_again =
                names.flags[id as usize] & LINKED != 0 && names.links.get(&id).is_some_and(|file| !seen.insert(*file));
            if !is_again {
                let bytes = if on_disk { names.size_here(id) } else { names.size(id) };
                total.files += 1;
                total.bytes += bytes;
                on_file(id, bytes);
            }
        }
    }
    Some(total)
}

/// Whether more is in a folder than we know. A link is not one: what it leads to is elsewhere.
fn is_partial(names: &Names, folder: u32) -> bool {
    names.is_unread(folder) || names.flags[folder as usize] & (CLOSED | CLOUD_ONLY) == CLOSED | CLOUD_ONLY
}

#[cfg(test)]
#[path = "../../tests/unit/names/totals.rs"]
mod tests;
