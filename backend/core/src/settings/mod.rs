//! The settings: one readable file that may be edited by hand.

mod file;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use file::{SettingsError, SettingsFile};

/// Everything the user can set. A missing field means its default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub show_hidden: bool,
    /// Folders are divided into Today, Yesterday and so on.
    pub group_by_date: bool,
    /// The panel beside the files with what is selected.
    pub show_details: bool,
    pub glass: Glass,
    pub motion: Motion,
    pub backspace: Backspace,
    /// Fields we do not know, such as those of a newer version. Kept as they are.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            show_hidden: false,
            group_by_date: false,
            show_details: true,
            glass: Glass::default(),
            motion: Motion::default(),
            backspace: Backspace::default(),
            other: Map::new(),
        }
    }
}

/// Light, dark, or whatever Windows uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Automatic,
    Light,
    Dark,
}

/// How much of the desktop shines through the title bar and the sidebar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Glass {
    Off,
    #[default]
    Subtle,
    Strong,
}

/// Whether anything on screen moves or fades.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    /// As the user chose for all of Windows.
    #[default]
    Automatic,
    Off,
}

/// What Backspace does in the file list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backspace {
    #[default]
    Back,
    /// To the folder above, as in old versions of Windows.
    Up,
}
