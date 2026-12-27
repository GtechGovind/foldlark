//! What somebody types in the address bar: which list fits it, and how the name in it begins.
//!
//! Nothing here asks the disk, so it is quick enough for every key.

use std::path::Path;

use super::typed_path;
use crate::items::ItemPath;

/// Where the suggestions for a typed text come from. The same list serves many letters.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum List {
    /// The folders in this one.
    Folders(ItemPath),
    /// Everything in the open folder, for a name without a path. Files too: one may be meant.
    Here(ItemPath),
    /// Names such as `%APPDATA%`.
    Variables,
    /// Names such as `shell:Startup`.
    Special,
    /// PCs in the network and Linux systems on this one.
    Computers,
    /// The shared folders of one PC.
    Shares(String),
    /// A folder of the Linux system that is used by default, such as `/home/`.
    Linux(String),
}

/// A typed text, taken apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typed {
    pub list: List,
    /// How the names in the list must begin, in small letters.
    pub start: String,
}

/// A terminal that can be opened by typing its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminal {
    CommandPrompt,
    PowerShell,
    WindowsTerminal,
}

impl Terminal {
    /// The one this text names, and nothing more than its name.
    pub fn named(text: &str) -> Option<Self> {
        let name = text.trim().to_lowercase();
        match name.strip_suffix(".exe").unwrap_or(&name) {
            "cmd" => Some(Self::CommandPrompt),
            "powershell" => Some(Self::PowerShell),
            "wt" => Some(Self::WindowsTerminal),
            _ => None,
        }
    }
}

/// Finds out what the user is typing. `here` is the open folder, and `variable` gives the value of a name
/// such as APPDATA. `None` when nothing can be suggested.
pub fn read_typed(text: &str, here: Option<&Path>, variable: &dyn Fn(&str) -> Option<String>) -> Option<Typed> {
    let text = text.trim_start_matches([' ', '"', '\u{202A}']);
    let lower = |name: &str| name.trim_end_matches('"').to_lowercase();
    if text.is_empty() {
        return None;
    }
    if lower(text).starts_with("shell:") {
        return Some(Typed { list: List::Special, start: lower(text) });
    }
    if text.starts_with('%') && !text[1..].contains('%') {
        return Some(Typed { list: List::Variables, start: lower(text) });
    }
    if text.starts_with('/') && !text.starts_with("//") {
        let end = text.rfind('/')? + 1;
        return Some(Typed { list: List::Linux(text[..end].into()), start: lower(&text[end..]) });
    }
    let text = with_values(text, variable).replace('/', r"\");
    if let Some(network) = text.strip_prefix(r"\\") {
        // `\\?\` and `\\.\` are other ways to write a path, not a PC.
        if !network.starts_with(['?', '.']) {
            return Some(match network.split_once('\\') {
                None => Typed { list: List::Computers, start: lower(&text) },
                Some((computer, share)) if !share.contains('\\') && !is_linux(computer) => {
                    Typed { list: List::Shares(computer.into()), start: lower(share) }
                }
                Some((computer, _)) if network.matches('\\').count() == 1 => {
                    debug_assert!(is_linux(computer));
                    Typed { list: List::Computers, start: lower(&text) }
                }
                Some(_) => in_folder(&text)?,
            });
        }
    }
    if !text.contains('\\') {
        let is_drive = text.len() == 2 && text.ends_with(':');
        let here = here.filter(|_| !is_drive)?;
        return Some(Typed { list: List::Here(here.to_owned()), start: lower(&text) });
    }
    in_folder(&text)
}

/// Whether this name in the network stands for the Linux systems of this PC.
pub fn is_linux(computer: &str) -> bool {
    ["wsl.localhost", "wsl$"].iter().any(|name| name.eq_ignore_ascii_case(computer))
}

fn in_folder(text: &str) -> Option<Typed> {
    let (folder, name) = text.rsplit_once('\\')?;
    let folder = typed_path(&format!(r"{folder}\"))?;
    Some(Typed { list: List::Folders(folder), start: name.trim_end_matches('"').to_lowercase() })
}

/// Puts the values in place of names such as `%APPDATA%`. Unknown ones stay as they are.
pub fn with_values(text: &str, variable: &dyn Fn(&str) -> Option<String>) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        let Some(length) = rest[start + 1..].find('%') else { break };
        let name = &rest[start + 1..start + 1 + length];
        match variable(name).filter(|_| !name.is_empty()) {
            Some(value) => {
                result.push_str(&rest[..start]);
                result.push_str(&value);
                rest = &rest[start + length + 2..];
            }
            // The second sign may begin a name itself, as in "50%%APPDATA%".
            None => {
                result.push_str(&rest[..=start + length]);
                rest = &rest[start + 1 + length..];
            }
        }
    }
    result + rest
}

#[cfg(test)]
#[path = "../../tests/unit/navigation/typed.rs"]
mod tests;
