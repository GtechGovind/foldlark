//! Theme files: colours by name, one readable file for each theme.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A theme as its file says it. Names of colours that this version does not know are kept and do nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeFile {
    /// What the list in the settings shows.
    pub name: String,
    /// Which of our own themes the missing colours come from.
    pub dark: bool,
    /// Such as "panel" and "#213047".
    pub colors: BTreeMap<String, String>,
}

/// Why a theme file is not in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeError {
    /// No theme, or a mistake in the text.
    Broken,
    /// One of the colours cannot be read.
    BadColor,
    TooLarge,
}

/// A theme is a few lines. More is some other file.
const MOST_BYTES: usize = 64 << 10;

impl ThemeError {
    /// A short fixed reason, for logs and for the frontend to turn into words.
    pub fn code(self) -> &'static str {
        match self {
            Self::Broken => "theme_broken",
            Self::BadColor => "theme_bad_color",
            Self::TooLarge => "theme_too_large",
        }
    }
}

impl ThemeFile {
    pub fn read(text: &[u8]) -> Result<Self, ThemeError> {
        if text.len() > MOST_BYTES {
            return Err(ThemeError::TooLarge);
        }
        let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
        // A plain list would be read as a theme without anything in it.
        let fields: Map<String, Value> = serde_json::from_slice(text).map_err(|_| ThemeError::Broken)?;
        let theme = Self::deserialize(Value::Object(fields)).map_err(|_| ThemeError::Broken)?;
        if theme.colors.values().any(|color| read_color(color).is_none()) {
            return Err(ThemeError::BadColor);
        }
        Ok(theme)
    }

    /// Red, green and blue of a colour in the file.
    pub fn color(&self, name: &str) -> Option<u32> {
        read_color(self.colors.get(name)?)
    }

    pub fn set(&mut self, name: &str, color: u32) {
        self.colors.insert(name.into(), format!("#{:06X}", color & 0xFF_FFFF));
    }

    pub fn write(&self) -> String {
        // Text and a list of texts always become JSON.
        let mut text = serde_json::to_string_pretty(self).unwrap_or_default();
        text.push('\n');
        text
    }
}

/// "#213047", or the short "#234".
fn read_color(text: &str) -> Option<u32> {
    let digits = text.trim().strip_prefix('#')?;
    if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let number = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        6 => Some(number),
        // Each digit stands for two of the same.
        3 => Some(
            [number >> 8, (number >> 4) & 0xF, number & 0xF].iter().fold(0, |all, part| (all << 8) | (part * 0x11)),
        ),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/settings/themes.rs"]
mod tests;
