//! How the user has set up Windows to see it better: contrast colours, larger text and the languages.

use crate::signal::{Signal, wait_any};
use std::{mem::size_of, time::Duration};
use windows::{
    Win32::{
        Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME},
        Graphics::Gdi::{
            COLOR_BTNFACE, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT,
            GetSysColor, SYS_COLOR_INDEX,
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW},
        },
    },
    core::PWSTR,
};

use super::{
    instance::has_animations,
    registry::{Heard, Key},
};

const ABOVE_TEXT: &str = r"Software\Microsoft";
const TEXT: &str = r"Software\Microsoft\Accessibility";
/// Colours, contrast and movement are below it.
const LOOK: &str = "Control Panel";
/// Windows changes many values one after the other.
const REST: Duration = Duration::from_millis(300);

/// The colours of the contrast theme in use, as red, green and blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContrastColors {
    pub window: u32,
    pub text: u32,
    pub button: u32,
    pub selected: u32,
    pub on_selected: u32,
    pub link: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ease {
    /// `None` without a contrast theme.
    pub contrast: Option<ContrastColors>,
    /// In percent. Windows allows 100 to 225.
    pub text: u16,
    pub has_animations: bool,
}

impl Ease {
    /// Reads it from Windows. Takes far less than a millisecond.
    pub fn read() -> Self {
        Self { contrast: contrast(), text: text_size(), has_animations: has_animations() }
    }
}

fn contrast() -> Option<ContrastColors> {
    let mut state = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    // SAFETY: Windows writes one structure of the size it is told, and the text it points to is not used.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            state.cbSize,
            Some((&raw mut state).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
        )
    };
    (read.is_ok() && state.dwFlags.0 & HCF_HIGHCONTRASTON.0 != 0).then(system_colors)
}

fn system_colors() -> ContrastColors {
    let color = |index: SYS_COLOR_INDEX| {
        // SAFETY: it takes a number and gives one.
        let [red, green, blue, _] = unsafe { GetSysColor(index) }.to_le_bytes();
        u32::from_be_bytes([0, red, green, blue])
    };
    ContrastColors {
        window: color(COLOR_WINDOW),
        text: color(COLOR_WINDOWTEXT),
        button: color(COLOR_BTNFACE),
        selected: color(COLOR_HIGHLIGHT),
        on_selected: color(COLOR_HIGHLIGHTTEXT),
        link: color(COLOR_HOTLIGHT),
    }
}

fn text_size() -> u16 {
    let size = Key::of_user().read(TEXT, "TextScaleFactor");
    // Nobody has changed it when it is not there.
    let size = size.ok().flatten().and_then(|value| value.number()).unwrap_or(100);
    size.clamp(100, 225) as u16
}

/// Calls `changed` with every new state until `stop` is set. Sleeps in between.
pub fn watch_ease(stop: &Signal, changed: &mut dyn FnMut(Ease)) {
    let root = Key::of_user();
    let mut now = Ease::read();
    loop {
        // Each of them hears one change.
        let look = root.hear(LOOK, true);
        // The key is not there until the user changes the size for the first time. Then it appears below its parent.
        let text = root.hear(TEXT, false).or_else(|| root.hear(ABOVE_TEXT, false));
        // Read after listening again, so that no change in between is missed.
        let new = Ease::read();
        if new != now {
            now = new;
            changed(new);
        }
        let heard: Vec<_> = look.iter().chain(&text).map(Heard::handle).collect();
        if heard.is_empty() || wait_any(&[&[stop.handle()], &*heard].concat(), None) == Some(0) || stop.wait(REST) {
            return;
        }
    }
}

/// The languages the user reads, the best one first, such as "de-DE".
pub fn languages() -> Vec<String> {
    let (mut count, mut length) = (0, 0);
    // SAFETY: without a buffer, Windows only writes the two numbers.
    let asked = unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut length) };
    let mut names = vec![0; length as usize];
    if asked.is_err() || names.is_empty() {
        return Vec::new();
    }
    let buffer = Some(PWSTR(names.as_mut_ptr()));
    // SAFETY: the buffer has the length that is passed, and outlives the call.
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buffer, &mut length) }.is_err() {
        return Vec::new();
    }
    names.split(|unit| *unit == 0).filter(|name| !name.is_empty()).map(String::from_utf16_lossy).collect()
}

#[cfg(test)]
#[path = "../../tests/unit/shell/ease.rs"]
mod tests;
