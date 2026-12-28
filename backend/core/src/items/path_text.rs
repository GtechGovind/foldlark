//! A path as text, written the way other programs want it.

use std::path::{Component, Path, PathBuf, Prefix};

use crate::operations::parts;

/// How a copied path is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathStyle {
    Full,
    /// In quotation marks, for a command line.
    Quoted,
    /// With the server's name instead of a drive letter, for other people on the network.
    Network,
    /// As seen from another folder.
    Relative,
    /// As Linux on this PC sees it.
    Linux,
    /// A `file:` address.
    Web,
    Name,
}

/// The path as text. `None` when it cannot be written this way: a file on this PC has no network path, and there
/// is no way from one drive to another.
///
/// `base` is where a relative path starts. A network path is made from the path on its server, so replace a drive
/// letter first.
pub fn path_text(path: &Path, style: PathStyle, base: &Path) -> Option<String> {
    let full = || path.to_string_lossy().into_owned();
    match style {
        PathStyle::Full => Some(full()),
        PathStyle::Quoted => Some(format!("\"{}\"", full())),
        PathStyle::Network => matches!(prefix(path)?, Prefix::UNC(..) | Prefix::VerbatimUNC(..)).then(full),
        PathStyle::Relative => relative(path, base).map(|path| path.to_string_lossy().into_owned()),
        PathStyle::Linux => linux(path),
        PathStyle::Web => web(path),
        // A drive has no name but its letter.
        PathStyle::Name => Some(path.file_name().map_or_else(full, |name| name.to_string_lossy().into_owned())),
    }
}

fn prefix(path: &Path) -> Option<Prefix<'_>> {
    match path.components().next() {
        Some(Component::Prefix(prefix)) => Some(prefix.kind()),
        _ => None,
    }
}

/// The names below the drive or share, with `/` before each.
fn below(path: &Path, write: impl Fn(&str) -> String) -> String {
    let names = path.components().filter_map(|part| match part {
        Component::Normal(name) => Some(format!("/{}", write(&name.to_string_lossy()))),
        _ => None,
    });
    names.collect()
}

fn relative(path: &Path, base: &Path) -> Option<PathBuf> {
    let (to, from) = (parts(path), parts(base));
    let shared = to.iter().zip(&from).take_while(|(one, other)| one == other).count();
    if shared == 0 {
        return None;
    }
    let mut way: PathBuf = std::iter::repeat_n("..", from.len() - shared).collect();
    // The drive is one part here, and so are the names after it.
    let names = path.components().filter(|part| matches!(part, Component::Normal(_)));
    way.extend(names.skip(shared - 1));
    Some(if way.as_os_str().is_empty() { ".".into() } else { way })
}

fn linux(path: &Path) -> Option<String> {
    let below = below(path, str::to_owned);
    match prefix(path)? {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            Some(format!("/mnt/{}{below}", char::from(letter).to_ascii_lowercase()))
        }
        // The files of Linux itself. The share is the name of the Linux system.
        Prefix::UNC(server, _) | Prefix::VerbatimUNC(server, _)
            if server.eq_ignore_ascii_case("wsl.localhost") || server.eq_ignore_ascii_case("wsl$") =>
        {
            Some(if below.is_empty() { "/".into() } else { below })
        }
        _ => None,
    }
}

fn web(path: &Path) -> Option<String> {
    let below = below(path, encode);
    match prefix(path)? {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            let end = if below.is_empty() { "/" } else { "" };
            Some(format!("file:///{}:{below}{end}", char::from(letter)))
        }
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            Some(format!("file://{}/{}{below}", encode(&server.to_string_lossy()), encode(&share.to_string_lossy())))
        }
        _ => None,
    }
}

/// Writes everything but plain letters, digits and `-._~` as `%` and two digits.
fn encode(name: &str) -> String {
    let mut text = String::with_capacity(name.len());
    for byte in name.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => text.push(byte.into()),
            _ => text.push_str(&format!("%{byte:02X}")),
        }
    }
    text
}

#[cfg(test)]
#[path = "../../tests/unit/items/path_text.rs"]
mod tests;
