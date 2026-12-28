//! What the app and `plugins/shell-host` say to each other. Everything arrives in parts, and the last answer is empty.

use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

/// One question.
#[derive(Serialize, Deserialize)]
pub enum Ask {
    /// What other programs add to the menu of `target`. Sends [`MenuPart`]s.
    Menu {
        target: Target,
        /// Add-ons that are not asked, by [`AddOn::id`].
        skip: Vec<String>,
        /// Slower, but after a crash it is clear who did it.
        one_by_one: bool,
    },
    /// Does what an entry of the menu stands for. Ends when the windows it opened are closed.
    Run { target: Target, choice: Choice },
    /// The places of "Send to". Sends one list of [`Place`]s.
    SendPlaces,
    /// Lets go of files over one of them, or over any other file such as a program.
    Send { files: Vec<PathBuf>, to: PathBuf },
    /// How files look to other programs, one after the other. Sends [`LookPart`]s with their places in the list.
    /// Pictures have at most `edge` pixels on each side.
    Looks { files: Vec<LookAt>, edge: u32 },
    /// What the preview program for this kind of file draws in a window of this size. Sends an [`Image`], and
    /// another one each time it changed until it is finished.
    Page { file: PathBuf, width: u32, height: u32 },
    /// Does something that Windows has for many files, such as `print` or `properties`.
    Verb { file: PathBuf, verb: String },
}

/// What the menu is for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub folder: PathBuf,
    /// Empty for the folder's own empty space.
    pub items: Vec<PathBuf>,
    /// The items were dragged to `folder` with the right button. Otherwise they are in it.
    pub is_drop: bool,
}

/// A part of another program that adds entries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddOn {
    /// Stays the same as long as it is installed.
    pub id: String,
    pub name: String,
    /// Comes with the cloud service that keeps these files in step.
    pub is_cloud: bool,
}

#[derive(Serialize, Deserialize)]
pub enum MenuPart {
    /// Only when asked one by one: the next word is about this one.
    Begins(AddOn),
    Entries(AddOn, Vec<Entry>),
    /// Did not answer in time, and is left out.
    Slow(AddOn),
}

/// One row of a menu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub label: String,
    pub icon: Option<Image>,
    pub is_blocked: bool,
    pub is_checked: bool,
    /// A line is above it.
    pub starts_group: bool,
    /// Opens these instead of doing something.
    pub below: Vec<Entry>,
    pub choice: Choice,
}

/// Finds an entry again. The menu itself is not kept, so the add-on is asked once more before it does something.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Choice {
    /// A classic add-on, by its class. The label makes sure that the number still means the same.
    Classic { class: String, number: u32, label: String },
    /// A new-style command, and the way down through its lists.
    Command { class: String, way: Vec<usize>, label: String },
    /// Something that a program wrote into the registry: `verb` below `key`.
    Verb { key: String, verb: String },
}

/// A place for "Send to".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    /// In the "Send to" folder of Windows.
    pub path: PathBuf,
    pub icon: Option<Image>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookAt {
    pub path: PathBuf,
    /// Its own icon, when it has another one than its kind.
    pub icon: bool,
    /// A picture of what is inside.
    pub inside: bool,
}

#[derive(Serialize, Deserialize)]
pub enum LookPart {
    /// The next word is about this file.
    Begins(usize),
    Icon(usize, Image),
    Inside(usize, Image),
    Badges(usize, Vec<Badge>),
}

/// A small sign on an icon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Badge {
    /// Leads to something else, like a shortcut.
    Link,
    /// Others in the network can open it.
    Shared,
    /// From another program. It has the size of the whole icon and is see-through around the sign.
    Other(Image),
}

/// A small picture: 4 bytes per pixel in the order red, green, blue, alpha, not premultiplied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Travels as text of two letters per byte, half as long as a list of numbers.
    #[serde(serialize_with = "to_text", deserialize_with = "from_text")]
    pub rgba: Vec<u8>,
}

impl Image {
    /// Whether it has as many bytes as its size says, and neither side is longer than `longest`.
    pub fn is_whole(&self, longest: u32) -> bool {
        let sides = [self.width, self.height];
        sides.iter().all(|side| (1..=longest).contains(side))
            && self.rgba.len() as u128 == u128::from(self.width) * u128::from(self.height) * 4
    }
}

const DIGITS: &[u8; 16] = b"0123456789abcdef";

fn to_text<S: Serializer>(bytes: &[u8], to: S) -> Result<S::Ok, S::Error> {
    let digits = |byte: &u8| [DIGITS[usize::from(byte >> 4)], DIGITS[usize::from(byte & 15)]].map(char::from);
    to.serialize_str(&bytes.iter().flat_map(digits).collect::<String>())
}

fn from_text<'a, D: Deserializer<'a>>(from: D) -> Result<Vec<u8>, D::Error> {
    let text = String::deserialize(from)?;
    let (pairs, rest) = text.as_bytes().as_chunks::<2>();
    let digit = |letter: u8| char::from(letter).to_digit(16).map(|digit| digit as u8);
    let bytes = pairs.iter().map(|[high, low]| Some(digit(*high)? << 4 | digit(*low)?)).collect::<Option<_>>();
    bytes.filter(|_| rest.is_empty()).ok_or_else(|| D::Error::custom("not two digits per byte"))
}

#[cfg(test)]
#[path = "../tests/unit/shell.rs"]
mod tests;
