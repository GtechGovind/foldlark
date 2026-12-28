//! Looks whether the text on the clipboard is a path. Anything else is not looked at further, kept or logged.

use std::path::{Component, Prefix};

use backend_core::{items::ItemPath, navigation::typed_path};
use windows::Win32::System::Ole::CF_UNICODETEXT;

use super::{
    clipboard::{Open, data, has_format},
    formats::read_text,
};

/// No path is longer. A longer text is something else, so it is not even copied out.
const LONGEST: usize = 32_767;

/// The path that was copied as text, on a drive of this PC. An app that answers slowly can make this wait.
pub fn path_on_clipboard() -> Option<ItemPath> {
    let text = CF_UNICODETEXT.0 as u32;
    let _open = has_format(text).then(Open::new)??;
    local_path(&read_text(data(text)?, LONGEST)?)
}

/// A path on another PC is left out: looking for it would sign the user in there, and anyone can write such a text.
fn local_path(text: &str) -> Option<ItemPath> {
    // Two paths, or a path in a text, are no place to go to.
    if text.trim().contains(['\n', '\r', '\0']) {
        return None;
    }
    let path = typed_path(text)?;
    let is_local =
        matches!(path.components().next(), Some(Component::Prefix(start)) if matches!(start.kind(), Prefix::Disk(_)));
    is_local.then_some(path)
}

#[cfg(test)]
#[path = "../../tests/unit/input/copied_path.rs"]
mod tests;
