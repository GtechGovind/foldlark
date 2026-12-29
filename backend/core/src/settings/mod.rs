//! The settings: one readable file that may be edited by hand.

mod carried;
mod columns;
mod explorer;
mod extensions;
mod file;
mod known_devices;
mod layout;
mod menus;
mod servers;
mod themes;
mod views;

use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize, de::IgnoredAny};
use serde_json::{Map, Value};

pub use carried::{Carried, Meeting, Seen};
pub use columns::{ColumnId, ColumnView, move_column, show_column, usual_columns};
pub use explorer::ExplorerChoices;
pub use extensions::{
    AddedAction, AddedColumn, AddedViewer, Extension, INTERFACE, MANIFEST, MOST_ITEMS, Manifest, Want,
};
pub use file::{SettingsError, SettingsFile};
pub use known_devices::KnownDevice;
pub use layout::{HomePart, Tool, home_parts, tools};
pub use menus::{MenuEdit, can_shift};
pub use servers::{Server, ServerKind};
pub use themes::{ThemeError, ThemeFile};
pub use views::{Applies, View, ViewAs, ViewRule, ViewSource, main_kind, rule_for};

use crate::{
    actions::{KeySet, UserKeys, own::OwnCommand},
    items::SortBy,
    operations::rename_rules::RenamePreset,
    organise::rules::FolderRules,
};

/// Reads a list without the entries that this version does not know, such as a step that a newer one saved. They must
/// not cost the user all other settings.
fn known<'de, D: Deserializer<'de>, T: Deserialize<'de>>(list: D) -> Result<Vec<T>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entry<T> {
        Known(T),
        Unknown(IgnoredAny),
    }
    let all = Vec::<Entry<T>>::deserialize(list)?;
    let of = |entry| match entry {
        Entry::Known(entry) => Some(entry),
        Entry::Unknown(_) => None,
    };
    Ok(all.into_iter().filter_map(of).collect())
}

/// Everything the user can set. A missing field means its default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub show_hidden: bool,
    /// Files that Windows itself needs.
    pub show_protected: bool,
    pub show_endings: bool,
    /// The columns beside the names, in their order.
    #[serde(deserialize_with = "columns::read")]
    pub columns: Vec<ColumnView>,
    /// The branch of a Git repository, and marks on what differs from its last commit.
    pub show_git: bool,
    pub sort_by: SortBy,
    pub sort_descending: bool,
    /// Folders come before files, in both directions.
    pub folders_first: bool,
    /// Folders are divided by this column, such as into Today, Yesterday and so on.
    pub group_by: Option<SortBy>,
    /// How folders open.
    pub open_as: ViewAs,
    /// How large those icons are, in pixels.
    pub icon_size: u16,
    /// A folder opens as it was left. Off means that a change in one folder is for all of them.
    pub remember_views: bool,
    /// Views for many folders at once.
    pub view_rules: Vec<ViewRule>,
    pub thumbnails: bool,
    /// Dates and times in full, as Windows writes them, and no words such as "Yesterday".
    pub full_dates: bool,
    /// What was changed today stands out.
    pub mark_new: bool,
    /// Large files stand out.
    pub mark_large: bool,
    /// Each kind of file has its sign and colour beside its type.
    pub mark_types: bool,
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
    pub touch: Touch,
    /// How round the sheets are, in pixels.
    pub corners: u16,
    /// How wide the sidebar is, in pixels.
    pub sidebar_width: u16,
    /// Of the terminal below the files, in pixels.
    pub terminal_height: u16,

    /// What "Terminal here" opens.
    pub terminal: Terminal,
    /// What the first window shows. Later ones open Home, or Downloads if that is chosen.
    pub start_in: StartIn,
    /// Off means no Home page at all.
    pub show_home: bool,
    /// The parts of Home from the top. Read it with [`home_parts`].
    pub home_order: Vec<String>,
    pub home_continue: bool,
    pub home_apps: bool,
    pub home_recent: bool,
    /// Files and apps to open together again.
    pub home_together: bool,
    /// The newest files of a drive that is plugged in.
    pub home_devices: bool,
    pub home_downloads: bool,
    pub home_drives: bool,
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
    /// A double click on the empty part of a folder goes to the folder above.
    pub empty_goes_up: bool,
    /// Scrolling over the sheets behind a folder opens them.
    pub stack_scroll: bool,
    /// Two fingers sideways on a touchpad go back and forward.
    pub swipe: bool,
    /// How far the fingers must move, in pixels.
    pub swipe_distance: u16,
    pub backspace: Backspace,
    pub typing: Typing,
    /// Which ready keys the app starts from.
    pub key_set: KeySet,
    /// Keys the user chose, by the name of their action.
    pub keys: UserKeys,
    /// The buttons above the files. Read it with [`tools`].
    pub toolbar: Vec<String>,
    /// The program for "Open in editor", by its short name. Empty means the first one found.
    pub editor: String,
    /// Keys that show or hide the app from everywhere.
    pub summon: SummonKeys,

    pub ask_before_delete: bool,
    /// Off means that Delete removes for good. The app still asks first then.
    pub use_recycle_bin: bool,
    pub same_name: SameName,
    /// Each copy is read back and compared with its original.
    pub verify_copies: bool,
    /// Copies keep the date of creation, permissions and gaps too.
    pub exact_copies: bool,
    /// Copying lets other programs go first.
    pub quiet_copies: bool,
    /// A message when long work ends while no window of ours is in front.
    pub tell_when_done: bool,
    /// Steps of a batch rename to use again.
    #[serde(deserialize_with = "known")]
    pub rename_presets: Vec<RenamePreset>,
    /// Commands the user added to the menu and Ctrl K.
    #[serde(deserialize_with = "known")]
    pub own_commands: Vec<OwnCommand>,
    /// Where the files of some folders belong.
    #[serde(deserialize_with = "known")]
    pub folder_rules: Vec<FolderRules>,

    /// The text of files in the preview, in pixels.
    pub code_text_size: u16,

    /// Where Ctrl K looks at first.
    pub search_in: SearchIn,
    /// Whose list of names Ctrl K asks.
    pub search_with: SearchWith,
    /// Installed apps among the results of Ctrl K.
    pub search_apps: bool,
    /// Pages of Windows' own settings among the results of Ctrl K.
    pub search_pages: bool,
    /// Files that Git ignores among the results of Ctrl K.
    pub search_ignored: bool,

    /// What other programs add to right-click menus.
    pub other_menus: bool,
    /// Add-ons of other programs that had trouble, or that the user turned off.
    pub add_ons: Vec<AddOn>,
    /// Add-ons that the user installed. [`Self::add_ons`] are parts of other programs.
    #[serde(deserialize_with = "extensions::readable")]
    pub extensions: Vec<Extension>,
    /// What the user changed in right-click menus, for each kind of file.
    pub menus: Vec<MenuEdit>,

    /// Search by our own list of names. Off means no list in memory and no work for it.
    pub index: bool,
    /// Drives the list leaves out, such as "E:".
    pub index_skips: Vec<String>,
    /// Keep the words of files in an index of our own, so text inside them is found at once.
    pub text_index: bool,
    /// The folders whose files that index reads. No others.
    pub text_index_folders: Vec<String>,
    /// Places on other computers, in the order of the sidebar.
    pub servers: Vec<Server>,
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
    /// A button with recent folders beside the Open and Save windows of other programs, while the app runs.
    pub dialog_folders: bool,
    /// Ask GitHub once a day for a newer version. The app sends nothing before the user turns this on.
    pub look_for_updates: bool,
    /// The screen of the first start was shown.
    pub welcomed: bool,
    /// Phones and PCs nearby see this PC while a window is open, and can ask to send files.
    pub receive_nearby: bool,
    /// PCs with this app that the user remembered for sharing. The one that came last is at the end.
    pub known_devices: Vec<KnownDevice>,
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
            columns: usual_columns(),
            show_git: true,
            sort_by: SortBy::default(),
            sort_descending: false,
            folders_first: true,
            group_by: None,
            open_as: ViewAs::default(),
            icon_size: 96,
            remember_views: true,
            view_rules: Vec::new(),
            thumbnails: true,
            full_dates: false,
            mark_new: false,
            mark_large: false,
            mark_types: false,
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
            touch: Touch::default(),
            corners: 20,
            sidebar_width: 220,
            terminal_height: 260,
            terminal: Terminal::default(),
            start_in: StartIn::default(),
            show_home: true,
            home_order: layout::home_order(),
            home_continue: true,
            home_apps: true,
            home_recent: true,
            home_together: true,
            home_devices: true,
            home_downloads: true,
            home_drives: true,
            recent_files: 8,
            new_tab: NewTab::default(),
            from_outside: OpensIn::default(),
            double_click_closes_tab: false,
            one_click: false,
            middle_click: OpensIn::default(),
            side_buttons: true,
            empty_goes_up: false,
            stack_scroll: true,
            swipe: true,
            swipe_distance: 120,
            backspace: Backspace::default(),
            typing: Typing::default(),
            key_set: KeySet::default(),
            keys: UserKeys::new(),
            toolbar: layout::toolbar(),
            editor: String::new(),
            summon: SummonKeys::default(),
            ask_before_delete: false,
            use_recycle_bin: true,
            same_name: SameName::default(),
            verify_copies: false,
            exact_copies: false,
            quiet_copies: false,
            tell_when_done: true,
            rename_presets: Vec::new(),
            own_commands: Vec::new(),
            folder_rules: Vec::new(),
            code_text_size: 14,
            search_in: SearchIn::default(),
            search_with: SearchWith::default(),
            search_apps: true,
            search_pages: true,
            other_menus: true,
            add_ons: Vec::new(),
            extensions: Vec::new(),
            menus: Vec::new(),
            search_ignored: true,
            index: true,
            index_skips: Vec::new(),
            text_index: false,
            text_index_folders: Vec::new(),
            servers: Vec::new(),
            keep_running: true,
            start_with_windows: false,
            from_explorer: Vec::new(),
            shared_folder: String::new(),
            photo_folders: Vec::new(),
            import_folder: String::new(),
            show_frame_times: false,
            not_on_taskbar: Vec::new(),
            dialog_folders: false,
            look_for_updates: false,
            welcomed: false,
            receive_nearby: false,
            known_devices: Vec::new(),
            window: None,
            other: Map::new(),
        }
    }
}

impl Settings {
    /// Remembers what an add-on did wrong. One that crashed is not used any more.
    pub fn note_trouble(&mut self, id: &str, name: &str, trouble: Trouble) {
        let is_off = trouble == Trouble::Crashed;
        match self.add_ons.iter_mut().find(|add_on| add_on.id == id) {
            Some(known) => (known.trouble, known.is_off) = (Some(trouble), known.is_off || is_off),
            None => self.add_ons.push(AddOn { id: id.into(), name: name.into(), trouble: Some(trouble), is_off }),
        }
    }

    /// Turns an add-on off, or on again. Then its trouble is forgotten too.
    pub fn use_add_on(&mut self, id: &str, is_on: bool) {
        if is_on {
            self.add_ons.retain(|add_on| add_on.id != id);
        } else if let Some(known) = self.add_ons.iter_mut().find(|add_on| add_on.id == id) {
            known.is_off = true;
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

impl Language {
    /// The first of the user's languages that we have too, or English. Names are such as "de-AT".
    pub fn best_of(names: &[String]) -> Self {
        let known = |name: &String| match name.split('-').next()?.to_ascii_lowercase().as_str() {
            "en" => Some(Self::English),
            "de" => Some(Self::German),
            _ => None,
        };
        names.iter().find_map(known).unwrap_or(Self::English)
    }
}

/// A part of another program that adds something to the app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddOn {
    pub id: String,
    pub name: String,
    pub trouble: Option<Trouble>,
    pub is_off: bool,
}

/// Why an add-on was left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trouble {
    /// It took too long. It is asked again the next time.
    Slow,
    /// It crashed. It stays off until the user turns it on.
    Crashed,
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

/// The program that opens for "Terminal here".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Terminal {
    /// Windows Terminal, or Windows PowerShell when it is not installed.
    #[default]
    Automatic,
    #[serde(rename = "powershell")]
    PowerShell,
    CommandPrompt,
    /// The usual Linux system of the user, from the Windows Subsystem for Linux.
    Linux,
}

/// The place of a new window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartIn {
    /// The windows and tabs that were open the last time.
    #[default]
    LastTime,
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

/// When buttons and rows are large enough for a finger.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Touch {
    /// While fingers are used, until the mouse is.
    #[default]
    Automatic,
    On,
    Off,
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

/// The keys to choose from. None of them has Ctrl and Alt together, which is AltGr and types signs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummonKeys {
    #[default]
    Off,
    CtrlShiftSpace,
    AltShiftSpace,
    WindowsShiftE,
    CtrlShiftF12,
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

/// Whose list of names the search box asks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchWith {
    #[default]
    Own,
    /// Windows Search. When it does not run or knows nothing, our own takes over.
    Windows,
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

#[cfg(test)]
#[path = "../../tests/unit/settings.rs"]
mod tests;
