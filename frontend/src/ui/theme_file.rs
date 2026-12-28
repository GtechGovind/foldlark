//! The user's own theme: puts the colours of its file in place of ours, and makes such a file from ours.

use backend_core::settings::ThemeFile;
use gpui::{App, Global, Rgba, rgb};

use super::theme::Colors;

/// The theme in use and what is wrong with its file.
#[derive(Default)]
pub struct OwnTheme {
    pub file: Option<ThemeFile>,
    /// As a key of the language file. The colours from before the mistake stay in use.
    pub problem: Option<&'static str>,
}

impl Global for OwnTheme {}

/// The least difference between texts and what is behind them, as the web's reading rules count it.
/// Less than this and nobody could find the way back to the settings.
const LEAST_CONTRAST: f32 = 2.;

type Field = fn(&mut Colors) -> &mut Rgba;

/// Every colour that a file can name. These names stay for good, because the files are the users' own.
const FIELDS: [(&str, Field); 26] = [
    ("frame", |colors| &mut colors.frame),
    ("behind_far", |colors| &mut colors.behind[0]),
    ("behind_near", |colors| &mut colors.behind[1]),
    ("background", |colors| &mut colors.background),
    ("panel", |colors| &mut colors.panel),
    ("raised", |colors| &mut colors.raised),
    ("line", |colors| &mut colors.line),
    ("text", |colors| &mut colors.text),
    ("muted", |colors| &mut colors.muted),
    ("accent", |colors| &mut colors.accent),
    ("on_accent", |colors| &mut colors.on_accent),
    ("accent_text", |colors| &mut colors.accent_text),
    ("selected", |colors| &mut colors.selected),
    ("danger", |colors| &mut colors.danger),
    ("success", |colors| &mut colors.success),
    ("folder_back", |colors| &mut colors.folder_back),
    ("folder_front", |colors| &mut colors.folder_front),
    ("page", |colors| &mut colors.page),
    ("page_edge", |colors| &mut colors.page_edge),
    ("document", |colors| &mut colors.document),
    ("image", |colors| &mut colors.image),
    ("video", |colors| &mut colors.video),
    ("code", |colors| &mut colors.code),
    ("sheet", |colors| &mut colors.sheet),
    ("pdf", |colors| &mut colors.pdf),
    ("archive", |colors| &mut colors.archive),
];

/// Whether the theme in use says dark or light. `None` when there is none.
pub fn is_dark(cx: &App) -> Option<bool> {
    Some(cx.try_global::<OwnTheme>()?.file.as_ref()?.dark)
}

/// Puts the colours of the theme in use over ours.
pub fn paint(colors: &mut Colors, cx: &App) {
    if let Some(file) = cx.try_global::<OwnTheme>().and_then(|own| own.file.as_ref()) {
        paint_with(colors, file);
    }
}

fn paint_with(colors: &mut Colors, file: &ThemeFile) {
    for (name, field) in FIELDS {
        if let Some(color) = file.color(name) {
            *field(colors) = rgb(color);
        }
    }
}

/// Whether texts can be told from what is behind them. `ours` are the colours for what the file does not say.
pub fn is_readable(file: &ThemeFile, mut ours: Colors) -> bool {
    paint_with(&mut ours, file);
    [ours.panel, ours.frame, ours.background].into_iter().all(|behind| contrast(ours.text, behind) >= LEAST_CONTRAST)
}

/// The colours in use as a theme to change.
pub fn from_colors(name: &str, mut colors: Colors) -> ThemeFile {
    let mut file = ThemeFile { name: name.into(), dark: colors.dark, ..ThemeFile::default() };
    for (name, field) in FIELDS {
        file.set(name, u32::from(*field(&mut colors)) >> 8);
    }
    file
}

/// From 1 for the same colour to 21 for black and white.
pub fn contrast(one: Rgba, other: Rgba) -> f32 {
    let part = |value: f32| if value <= 0.03928 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) };
    let light = |color: Rgba| 0.2126 * part(color.r) + 0.7152 * part(color.g) + 0.0722 * part(color.b);
    let (one, other) = (light(one), light(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

#[cfg(test)]
#[path = "../../tests/unit/ui/theme_file.rs"]
mod tests;
