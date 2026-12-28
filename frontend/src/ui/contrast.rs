//! Our colours made from those of a contrast theme of Windows.
//!
//! Such a theme has six colours and we draw more kinds of things. What lies behind texts is mixed from them so that
//! the theme's own text colour can always be read on it.

use backend_engine::ease::ContrastColors;
use gpui::{Rgba, rgb};

use super::{
    theme::{Colors, mix, ours},
    theme_file::contrast,
};

/// The least contrast of texts, by the web's reading rules.
const READABLE: f32 = 4.5;

pub fn colors(from: &ContrastColors) -> Colors {
    let [window, text, selected, on_selected, link] =
        [from.window, from.text, from.selected, from.on_selected, from.link].map(rgb);
    let is_dark = contrast(window, rgb(0xFF_FFFF)) > contrast(window, rgb(0x00_0000));
    let selection = behind_text(selected, window, text, 1.);
    let raised = behind_text(text, window, text, 0.15);
    let sheets = [window, raised, selection];
    let is_readable = |color: Rgba| sheets.iter().all(|behind| contrast(color, *behind) >= READABLE);
    let accent_text = [link, selected].into_iter().find(|color| is_readable(*color)).unwrap_or(text);
    Colors {
        frame: window,
        behind: [raised; 2],
        background: window,
        panel: window,
        raised,
        // Also behind controls that have a text on them.
        line: behind_text(text, window, text, 1.),
        text,
        // Nothing is pale in a contrast theme, and words say what is dangerous.
        muted: text,
        danger: text,
        success: text,
        accent: selected,
        on_accent: on_selected,
        accent_text,
        selected: selection,
        folder_back: text,
        folder_front: selected,
        page: window,
        page_edge: text,
        dark: is_dark,
        ..ours(is_dark)
    }
}

/// As much of `color` over the window, but not more than `most`, as leaves `text` readable on it.
fn behind_text(color: Rgba, window: Rgba, text: Rgba, most: f32) -> Rgba {
    let parts = (0..=20).rev().map(|step| step as f32 / 20. * most);
    parts.map(|part| mix(color, window, part)).find(|behind| contrast(text, *behind) >= READABLE).unwrap_or(window)
}

#[cfg(test)]
#[path = "../../tests/unit/ui/contrast.rs"]
mod tests;
