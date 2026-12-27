//! The settings: one readable file that may be edited by hand.

mod file;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use file::{SettingsError, SettingsFile};

/// Everything the user can set. A missing field means its default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub show_hidden: bool,
    /// Fields we do not know, such as those of a newer version. Kept as they are.
    #[serde(flatten)]
    pub other: Map<String, Value>,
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
