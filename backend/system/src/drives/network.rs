//! Finds the server behind a drive letter.

use std::path::{Component, Path, PathBuf, Prefix};

use windows::{
    Win32::NetworkManagement::WNet::WNetGetConnectionW,
    core::{HSTRING, PWSTR},
};

/// The longest path Windows accepts, with its closing zero.
const LONGEST: usize = 32_768;

/// The path with the server's name instead of a connected drive letter. Any other path stays as it is.
///
/// Never waits for the server, because Windows remembers what each letter stands for.
pub fn on_network(path: &Path) -> PathBuf {
    let Some(Component::Prefix(prefix)) = path.components().next() else { return path.to_owned() };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else { return path.to_owned() };
    let Some(mut share) = share(letter) else { return path.to_owned() };
    share.extend(path.components().filter(|part| matches!(part, Component::Normal(_))));
    share
}

/// What the letter is connected to. `None` for a drive of this PC.
fn share(letter: u8) -> Option<PathBuf> {
    let mut name = vec![0; LONGEST];
    let mut length = LONGEST as u32;
    let drive = HSTRING::from(format!("{}:", char::from(letter)));
    // SAFETY: both texts outlive the call, and Windows writes at most `length` letters.
    unsafe { WNetGetConnectionW(&drive, Some(PWSTR(name.as_mut_ptr())), &mut length) }.ok().ok()?;
    let end = name.iter().position(|unit| *unit == 0)?;
    Some(String::from_utf16_lossy(&name[..end]).into())
}

#[cfg(test)]
#[path = "../../tests/unit/drives/network.rs"]
mod tests;
