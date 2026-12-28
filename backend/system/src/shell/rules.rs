//! What an administrator of this PC or its network turned off. Windows keeps it in the registry, and File Explorer
//! follows the same rules. We only read them.

use std::{
    path::{Component, Path, Prefix},
    sync::OnceLock,
};

use super::registry::Key;

const RULES: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";

/// Whether a rule that is on or off is on, for this user or for all.
pub fn is_set(name: &str) -> bool {
    number(name) != 0
}

/// Whether the right mouse button may open a menu. Read once, because Windows reads it at sign-in too.
pub fn allow_menus() -> bool {
    static ALLOW: OnceLock<bool> = OnceLock::new();
    *ALLOW.get_or_init(|| !is_set("NoViewContextMenu"))
}

/// The number of a rule. With one for all users and one for this one, both count.
fn number(name: &str) -> u32 {
    let numbers = [Key::of_machine(), Key::of_user()].map(|root| root.number(RULES, name).unwrap_or_default());
    numbers[0] | numbers[1]
}

/// Drives with a rule: one bit for each letter, A first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drives(u32);

impl Drives {
    /// Those that are not shown. They can still be opened by their name.
    pub fn hidden() -> Self {
        Self(number("NoDrives") | number("NoViewOnDrive"))
    }

    /// Those that cannot be opened at all.
    pub fn closed() -> Self {
        Self(number("NoViewOnDrive"))
    }

    /// Whether `path` is on one of them.
    pub fn have(self, path: &Path) -> bool {
        let Some(Component::Prefix(start)) = path.components().next() else { return false };
        let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = start.kind() else { return false };
        let place = letter.to_ascii_uppercase().wrapping_sub(b'A');
        place < 26 && self.0 & (1 << place) != 0
    }
}

#[cfg(test)]
#[path = "../../tests/unit/shell/rules.rs"]
mod tests;
