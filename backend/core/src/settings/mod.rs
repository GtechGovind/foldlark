//! The settings: one readable file that may be edited by hand.

mod carried;
mod explorer;
mod file;
mod layout;
#[cfg(test)]
#[path = "../../tests/unit/settings.rs"]
mod tests;
mod themes;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use carried::{Carried, Meeting, Seen};
pub use explorer::ExplorerChoices;
pub use file::{SettingsError, SettingsFile};
pub use layout::{HomePart, Tool, home_parts, tools};
pub use themes::{ThemeError, ThemeFile};

use crate::{
    actions::{KeySet, UserKeys},
    items::SortBy,
};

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
    /// Folders come before files, in both directions.
    pub folders_first: bool,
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

    pub language: Language,
    /// The name of a theme file in the app's folder. Empty for our own two themes.
    pub theme_file: String,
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
    /// How wide the sidebar is, in pixels.
    pub sidebar_width: u16,

    /// What a new window without a folder shows.
    pub start_in: StartIn,
    /// Off means no Home page at all.
    pub show_home: bool,
    /// The parts of Home from the top. Read it with [`home_parts`].
    pub home_order: Vec<String>,
    pub home_continue: bool,
    pub home_apps: bool,
    pub home_recent: bool,
    /// How many recent files Home lists.
    pub recent_files: u16,

    /// What a new tab shows.
    pub new_tab: NewTab,
    /// Where a folder opens that another program asks for.
    pub from_outside: OpensIn,
    /// Two clicks on a tab close it.
    pub double_click_closes_tab: bool,

    /// One click opens, instead of two.
    pub one_click: bool,
    /// Where a folder opens after a click with the middle button.
    pub middle_click: OpensIn,
    /// The side buttons of the mouse go back and forward.
    pub side_buttons: bool,
    /// Scrolling over the sheets behind a folder opens them.
    pub stack_scroll: bool,
    /// Two fingers sideways on a touchpad go back and forward.
    pub swipe: bool,
    /// How far the fingers must move, in pixels.
    pub swipe_distance: u16,
    pub backspace: Backspace,
    pub typing: Typing,
    /// Keys the user chose, by the name of their action.
    /// Which ready keys the app starts from.
    pub key_set: KeySet,
    pub keys: UserKeys,
    /// The buttons above the files. Read it with [`tools`].
    pub toolbar: Vec<String>,
    /// The program for "Open in editor", by its short name. Empty means the first one found.
    pub editor: String,

    pub ask_before_delete: bool,
    /// Off means that Delete removes for good. The app still asks first then.
    pub use_recycle_bin: bool,
    pub same_name: SameName,

    /// The text of files in the preview, in pixels.
    pub code_text_size: u16,

    /// Where Ctrl K looks at first.
    pub search_in: SearchIn,
    /// Installed apps among the results of Ctrl K.
    pub search_apps: bool,
    /// Pages of Windows' own settings among the results of Ctrl K.
    pub search_pages: bool,

    /// Search by our own list of names. Off means no list in memory and no work for it.
    pub index: bool,
    /// Drives the list leaves out, such as "E:".
    pub index_skips: Vec<String>,
    /// Stay ready without a window after the last one closes.
    pub keep_running: bool,
    pub start_with_windows: bool,
    /// What came over from File Explorer once: names of settings, and paths of pins.
    pub from_explorer: Vec<String>,
    /// A folder through which several PCs share these settings. Empty when they do not.
    pub shared_folder: String,
    /// The folders whose photos and videos are shown by date. Without any it is Windows' Pictures folder.
    pub photo_folders: Vec<String>,
    /// Where photos from a camera go. Empty means the first photo folder.
    pub import_folder: String,
    /// How long the window takes to draw, in a corner of it.
    pub show_frame_times: bool,
    /// Folders the user has taken off the list of the taskbar icon.
    pub not_on_taskbar: Vec<String>,
    /// Where the last window was, for the next one.
    pub window: Option<WindowPlace>,
    /// Fields we do not know, such as those of a newer version. Kept as they are.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Settings {
    /// Adds folders whose photos are shown, each once. The first ones come beside `usual`, which count without any.
    pub fn add_photo_folders(&mut self, usual: &[PathBuf], new: &[PathBuf]) {
        let first = if self.photo_folders.is_empty() { usual } else { &[] };
        // A name that is not valid text cannot be saved.
        for folder in first.iter().chain(new).filter_map(|folder| folder.to_str()) {
            if !self.photo_folders.iter().any(|known| known.eq_ignore_ascii_case(folder)) {
                self.photo_folders.push(folder.into());
            }
        }
    }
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
            folders_first: true,
            group_by_date: false,
            open_as_icons: false,
            icon_size: 96,
            thumbnails: true,
            show_details: true,
            show_free_space: true,
            language: Language::default(),
            theme_file: String::new(),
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
            sidebar_width: 220,
            start_in: StartIn::default(),
            show_home: true,
            home_order: layout::home_order(),
            home_continue: true,
            home_apps: true,
            home_recent: true,
            recent_files: 8,
            new_tab: NewTab::default(),
            from_outside: OpensIn::default(),
            double_click_closes_tab: false,
            one_click: false,
            middle_click: OpensIn::default(),
            side_buttons: true,
            stack_scroll: true,
            swipe: true,
            swipe_distance: 120,
            backspace: Backspace::default(),
            typing: Typing::default(),
            key_set: KeySet::default(),
            keys: UserKeys::new(),
            toolbar: layout::toolbar(),
            editor: String::new(),
            ask_before_delete: false,
            use_recycle_bin: true,
            same_name: SameName::default(),
            code_text_size: 14,
            search_in: SearchIn::default(),
            search_apps: true,
            search_pages: true,
            index: true,
            index_skips: Vec::new(),
            keep_running: true,
            start_with_windows: false,
            from_explorer: Vec::new(),
            shared_folder: String::new(),
            photo_folders: Vec::new(),
            import_folder: String::new(),
            show_frame_times: false,
            not_on_taskbar: Vec::new(),
            window: None,
            other: Map::new(),
        }
    }
}

/// The size and place of a window on the desktop, in pixels before scaling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPlace {
    pub left: i32,
    pub top: i32,
    pub width: u16,
    pub height: u16,
    pub maximized: bool,
}

/// The language of every text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// The first language of Windows that we have too.
    #[default]
    Automatic,
    English,
    German,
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

/// The place of a new window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartIn {
    #[default]
    Home,
    Downloads,
}

/// The place of a new tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewTab {
    #[default]
    Home,
    /// The place of the active tab once more.
    SameFolder,
}

/// Where a folder opens that is not shown in the active tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpensIn {
    #[default]
    Tab,
    Window,
}

/// What letters do in the file list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Typing {
    /// To the next item that starts with them.
    #[default]
    Jump,
    /// Into the box that filters the folder.
    Filter,
}

/// What happens when a copied or moved file finds its name taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SameName {
    #[default]
    Ask,
    KeepBoth,
    Skip,
    /// Replace it when the new one is newer, otherwise skip.
    NewerOnly,
    Replace,
}

/// Where the search box looks when it opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchIn {
    #[default]
    Everywhere,
    /// The open folder and everything below it.
    Folder,
}
