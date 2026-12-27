//! Where a downloaded file came from. Browsers write it beside the content, and Windows reads it too.

use std::{
    ffi::OsString,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use crate::folders::long_path;

/// Such a note is short. More than this is something else.
const MOST: u64 = 16 * 1024;

/// The website, such as "example.com". `None` when the file has no note, or it does not say.
pub fn origin(file: &Path) -> Option<String> {
    let mut name: OsString = long_path(file).ok()?.into();
    name.push(":Zone.Identifier");
    let mut note = Vec::new();
    File::open(PathBuf::from(name)).ok()?.take(MOST).read_to_end(&mut note).ok()?;
    site(&String::from_utf8_lossy(&note))
}

/// The page with the link says more than the server that sent the file.
fn site(note: &str) -> Option<String> {
    let value = |key: &str| note.lines().find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='));
    ["ReferrerUrl", "HostUrl"].iter().filter_map(|key| host(value(key)?)).next()
}

fn host(address: &str) -> Option<String> {
    let address = address.trim();
    let rest = address.strip_prefix("https://").or_else(|| address.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    // A name and password may stand in front, and a port behind.
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next()?.trim_start_matches("www.").to_lowercase();
    (!host.is_empty()).then_some(host)
}

#[cfg(test)]
#[path = "../../tests/unit/security/origin.rs"]
mod tests;
