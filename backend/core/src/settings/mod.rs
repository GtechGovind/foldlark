//! The settings: one readable file that may be edited by hand.

mod file;
#[cfg(test)]
#[path = "../../tests/unit/settings.rs"]
mod tests;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use file::{SettingsError, SettingsFile};

use crate::items::SortBy;

/// Everything the user can set. A missing field means its default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub show_hidden: bool,
    /// Files that Windows itself needs.
    pub show_protected: bool,
    pub show_endings: bool,
    pub sort_by: SortBy,
    pub sort_descending: bool,
    /// Folders are divided into Today, Yesterday and so on.
    pub group_by_date: bool,
    /// Folders open as icons instead of rows.
    pub open_as_icons: bool,
    /// How large those icons are, in pixels.
    pub icon_size: u16,
    pub thumbnails: bool,
    /// The panel beside the files with what is selected.
    pub show_details: bool,
    /// Free space beside each drive.
    pub show_free_space: bool,

    pub accent: Accent,
    /// Folders in the accent instead of yellow.
    pub accent_folders: bool,
    pub blur: Blur,
    /// How much of what is behind shows through the window's edge, in percent.
    pub see_through: u16,
    /// How strong the shadows are, in percent.
    pub shadow: u16,
    pub motion: Motion,
    /// How fast things move, in percent of the usual.
    pub motion_speed: u16,
    /// How far things move, in percent.
    pub movement: u16,
    pub text_size: u16,
    pub row_height: u16,
    /// How round the sheets are, in pixels.
    pub corners: u16,

    pub home_continue: bool,
    pub home_apps: bool,
    pub home_recent: bool,

    /// One click opens, instead of two.
    pub one_click: bool,
    /// Scrolling over the sheets behind a folder opens them.
    pub stack_scroll: bool,
    /// Two fingers sideways on a touchpad go back and forward.
    pub swipe: bool,
    /// How far the fingers must move, in pixels.
    pub swipe_distance: u16,
    pub backspace: Backspace,
    pub ask_before_delete: bool,

    /// Search by our own list of names. Off means no list in memory and no work for it.
    pub index: bool,
    /// Drives the list leaves out, such as "E:".
    pub index_skips: Vec<String>,
    /// Stay ready without a window after the last one closes.
    pub keep_running: bool,
    pub start_with_windows: bool,
    /// Fields we do not know, such as those of a newer version. Kept as they are.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            show_hidden: false,
            show_protected: false,
            show_endings: true,
            sort_by: SortBy::default(),
            sort_descending: false,
            group_by_date: false,
            open_as_icons: false,
            icon_size: 96,
            thumbnails: true,
            show_details: true,
            show_free_space: true,
            accent: Accent::default(),
            accent_folders: false,
            blur: Blur::default(),
            see_through: 20,
            shadow: 50,
            motion: Motion::default(),
            motion_speed: 100,
            movement: 50,
            text_size: 14,
            row_height: 40,
            corners: 20,
            home_continue: true,
            home_apps: true,
            home_recent: true,
            one_click: false,
            stack_scroll: true,
            swipe: true,
            swipe_distance: 120,
            backspace: Backspace::default(),
            ask_before_delete: false,
            index: true,
            index_skips: Vec::new(),
            keep_running: true,
            start_with_windows: false,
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

/// The colour of buttons and of what is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    #[default]
    Blue,
    Teal,
    Green,
    Orange,
    Red,
    Purple,
}

/// How soft the desktop looks behind the window's edge. Windows has these steps and none between.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blur {
    /// A plain colour.
    Off,
    Low,
    Medium,
    /// Only a tint of the wallpaper.
    #[default]
    High,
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
