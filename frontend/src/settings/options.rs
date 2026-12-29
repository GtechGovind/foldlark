//! What a page of the settings is made of. The pages are plain lists, so the search finds everything in them.

use backend_core::{
    actions::Area,
    settings::{HomePart, Settings},
};

use super::{arrange::home_name, shortcuts::actions_about};
use crate::ui::text::{decimal, t, t_with};

pub struct Page {
    /// Its name, as a key of the language file.
    pub title: &'static str,
    pub icon: &'static str,
    /// Two columns, or one below the other when there is no room.
    pub columns: [&'static [Group]; 2],
}

pub struct Group {
    pub title: &'static str,
    pub rows: &'static [Setting],
}

pub struct Setting {
    pub label: &'static str,
    pub control: Control,
}

/// How a setting is changed. The functions read and write the one field it stands for.
pub enum Control {
    Switch(fn(&Settings) -> bool, fn(&mut Settings, bool)),
    /// A few values, all in sight.
    Choice(&'static [Pick]),
    /// More values, in a menu.
    List(&'static [Pick]),
    Slider(Range),
    Accent,
    /// Drawn by a page itself.
    Part(Part),
}

pub struct Pick {
    pub label: &'static str,
    pub is_chosen: fn(&Settings) -> bool,
    pub choose: fn(&mut Settings),
}

pub struct Range {
    pub least: u16,
    pub most: u16,
    pub step: u16,
    /// Half as much and twice as much are equally far from the middle.
    pub is_doubling: bool,
    pub read: fn(&Settings) -> u16,
    pub write: fn(&mut Settings, u16),
    pub words: Words,
}

/// How the value of a slider is written behind it.
#[derive(Clone, Copy)]
pub enum Words {
    Pixels,
    Percent,
    /// 100 is "1.0x".
    Times,
    Number,
    /// One name for each part of the range.
    Names(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Sample,
    Drives,
    IndexState,
    TextFolders,
    TextIndex,
    Explore,
    Never,
    AddOns,
    Extensions,
    Scripts,
    Shortcuts,
    /// The keys of all actions that work there.
    Keys(Area),
    ResetKeys,
    Toolbar,
    HomeParts,
    Editor,
    OwnTheme,
    Carry,
    SharedFolder,
    FromExplorer,
    Connections,
    KnownDevices,
    Summon,
    Takeover,
    AutoPlay,
    PhotoFolders,
    ImportFolder,
    Quit,
    Version,
    DailyLook,
    SettingsFile,
    Diagnostics,
    Reset,
}

impl Setting {
    /// Whether the user means this one. `wanted` is in small letters.
    pub fn is_about(&self, wanted: &str) -> bool {
        let has = |key: &'static str| t(key).to_lowercase().contains(wanted);
        has(self.label)
            || match &self.control {
                Control::Choice(picks) | Control::List(picks) => picks.iter().any(|pick| has(pick.label)),
                Control::Part(Part::Keys(area)) => actions_about(*area, wanted).next().is_some(),
                Control::Part(Part::HomeParts) => HomePart::ALL.iter().any(|part| has(home_name(*part))),
                _ => false,
            }
    }

    /// An app that runs from a folder changes nothing in Windows, and ends with its last window.
    pub fn is_offered(&self, is_portable: bool) -> bool {
        const OF_WINDOWS: [&str; 4] =
            ["settings.takeover", "settings.start_with_windows", "settings.keep_running", "settings.autoplay"];
        !OF_WINDOWS.contains(&self.label) || !is_portable
    }
}

impl Range {
    pub fn say(&self, value: u16) -> String {
        match self.words {
            Words::Pixels => t_with("settings.pixels", value),
            Words::Percent => t_with("settings.percent", value),
            Words::Times => t_with("settings.times", decimal(f64::from(value) / 100., 1)),
            Words::Number => value.to_string(),
            Words::Names(names) => {
                let part = usize::from(value.saturating_sub(self.least)) * names.len();
                let part = part / (usize::from(self.most - self.least) + 1);
                names.get(part).map_or_else(String::new, |name| t(name).to_string())
            }
        }
    }
}
