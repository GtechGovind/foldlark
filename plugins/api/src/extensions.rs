//! What the app asks an add-on that somebody else wrote, and what it answers.
//!
//! This is the interface for authors, described in `docs/add-ons.md`. Add-ons are out there for good, so a change
//! that an older one would not understand needs a new [`INTERFACE`](backend_core::settings::INTERFACE), and the old
//! one goes on working.
//!
//! An add-on sends one answer for each question, never parts.

use serde::{Deserialize, Serialize};

/// The most new files from one action.
pub const MOST_FILES: usize = 100;
/// The longest side of a picture, in pixels.
pub const WIDEST: u32 = 4096;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Question {
    /// The user chose a row in the menu. Answered with [`Made`].
    Action { id: String, items: Vec<Item> },
    /// What a column shows for each of these files. Answered with a list of texts in the same order, with `null`
    /// for what has none.
    Column { id: String, items: Vec<Item> },
    /// The preview of a file. A picture should fit into `width` and `height`. Answered with [`Shown`].
    View { id: String, item: Item, width: u32, height: u32 },
}

/// A file or folder. What the add-on did not want is `null`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// Its name without the folder. With the want `names`.
    pub name: Option<String>,
    pub size: Option<u64>,
    /// When it was changed, in seconds since 1970.
    pub changed: Option<i64>,
    pub is_folder: bool,
    /// The number of an open Windows handle, only for reading, from the start of the file. The add-on closes it.
    /// With the want `read`, and never for a folder.
    pub file: Option<u64>,
}

/// What an action did.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Made {
    /// The app shows this to the user.
    pub tell: Option<String>,
    /// The app asks the user, and saves them beside the items. With the want `write`.
    pub files: Vec<NewFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewFile {
    pub name: String,
    pub content: Content,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Content {
    Text(String),
    Base64(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shown {
    Text(String),
    /// Rows of cells. The first row has the names of the columns.
    Table(Vec<Vec<String>>),
    /// 4 bytes for each pixel, line by line from the top: red, green, blue, alpha.
    Picture {
        width: u32,
        height: u32,
        base64: String,
    },
}

impl Content {
    /// `None` when it is not Base64 at all.
    pub fn bytes(self) -> Option<Vec<u8>> {
        match self {
            Self::Text(text) => Some(text.into_bytes()),
            Self::Base64(text) => from_base64(&text),
        }
    }
}

/// The usual letters, with or without `=` at the end. `None` for anything else.
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let letters = text.trim_end_matches('=').as_bytes();
    if letters.len() % 4 == 1 {
        return None;
    }
    let mut bytes = Vec::with_capacity(letters.len() / 4 * 3 + 2);
    for group in letters.chunks(4) {
        let mut all = 0_u32;
        for letter in group {
            let value = match letter {
                b'A'..=b'Z' => letter - b'A',
                b'a'..=b'z' => letter - b'a' + 26,
                b'0'..=b'9' => letter - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            all = all << 6 | u32::from(value);
        }
        all <<= 6 * (4 - group.len());
        bytes.extend_from_slice(&all.to_be_bytes()[1..group.len()]);
    }
    Some(bytes)
}

#[cfg(test)]
#[path = "../tests/unit/extensions.rs"]
mod tests;
