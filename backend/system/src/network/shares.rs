//! The PCs that have a network drive here.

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

#[cfg(test)]
#[path = "../../tests/unit/network/shares.rs"]
mod tests;
