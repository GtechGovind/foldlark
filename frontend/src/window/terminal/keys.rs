//! What the keys send, and how text comes from an input method.

use std::ops::Range;

use backend_core::actions::{ActionId, Focus, Found, KeyMap, Press};
use gpui::{
    Bounds, Context, EntityInputHandler, InputPreference, Keystroke, KeystrokeEvent, Pixels, Point, UTF16Selection,
    Window, point,
};

use super::TerminalView;
use crate::{app::Command, ui::keys::keys};

/// What a key means here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Key {
    /// Send these codes.
    Send(String),
    Copy,
    /// Copies when something is selected, and else stops what runs.
    CopyOrStop,
    Paste,
    /// Scroll by so many pages, up for a positive number.
    Page(i8),
    /// An action of the window.
    Run(ActionId),
}

/// `None` for keys that type a letter, which comes as text, and for those of the window.
pub(super) fn meaning(pressed: &Keystroke, wants_app_keys: bool, keys: &KeyMap) -> Option<Key> {
    let held = pressed.modifiers;
    let key = pressed.key.as_str();
    if held.platform || held.function {
        return None;
    }
    let press = Press { ctrl: held.control, alt: held.alt, shift: held.shift, key: key.to_lowercase() };
    let action = match keys.find(None, &press, Focus::TextBox) {
        Found::Action(action) => Some(action),
        Found::Waits | Found::Nothing => None,
    };
    match (held.control, held.shift, held.alt, key) {
        (true, _, false, "v") | (false, true, false, "insert") => return Some(Key::Paste),
        (true, false, false, "c") => return Some(Key::CopyOrStop),
        (true, true, false, "c") => return Some(Key::Copy),
        (false, true, false, "pageup") => return Some(Key::Page(1)),
        (false, true, false, "pagedown") => return Some(Key::Page(-1)),
        // A terminal has no codes for these, so the window keeps them.
        (true, _, _, "tab" | "f4") | (true, true, ..) | (_, _, true, "f4") => {
            return action.map(Key::Run);
        }
        _ => {}
    }
    if action == Some(ActionId::ShowTerminal) {
        return Some(Key::Run(ActionId::ShowTerminal));
    }
    codes(pressed, wants_app_keys).map(Key::Send)
}

/// The codes that every terminal uses, after the VT100 and xterm.
fn codes(pressed: &Keystroke, wants_app_keys: bool) -> Option<String> {
    let held = pressed.modifiers;
    // Of the held keys: 1 for none, and 1, 2 and 4 more for Shift, Alt and Ctrl.
    let number = 1 + u8::from(held.shift) + 2 * u8::from(held.alt) + 4 * u8::from(held.control);
    let letter = |last: char| match (number, wants_app_keys) {
        (1, true) => format!("\u{1b}O{last}"),
        (1, false) => format!("\u{1b}[{last}"),
        _ => format!("\u{1b}[1;{number}{last}"),
    };
    let function = |last: char| if number == 1 { format!("\u{1b}O{last}") } else { letter(last) };
    let tilde = |key: u8| if number == 1 { format!("\u{1b}[{key}~") } else { format!("\u{1b}[{key};{number}~") };
    let alt = if held.alt { "\u{1b}" } else { "" };
    Some(match pressed.key.as_str() {
        "enter" => format!("{alt}\r"),
        "escape" => "\u{1b}".into(),
        "tab" if held.shift => "\u{1b}[Z".into(),
        "tab" => "\t".into(),
        // With Ctrl it takes a whole word.
        "backspace" => format!("{alt}{}", if held.control { '\u{8}' } else { '\u{7f}' }),
        "up" => letter('A'),
        "down" => letter('B'),
        "right" => letter('C'),
        "left" => letter('D'),
        "home" => letter('H'),
        "end" => letter('F'),
        "insert" => tilde(2),
        "delete" => tilde(3),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "f1" => function('P'),
        "f2" => function('Q'),
        "f3" => function('R'),
        "f4" => function('S'),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        "space" if held.control => format!("{alt}\0"),
        key if held.control => {
            let sign = key.bytes().next().filter(|_| key.len() == 1)?;
            // Ctrl takes away the upper bits of a letter.
            matches!(sign, b'a'..=b'z' | b'[' | b'\\' | b']').then(|| format!("{alt}{}", char::from(sign & 0x1F)))?
        }
        key if held.alt && key.chars().count() == 1 => {
            format!("{alt}{}", if held.shift { key.to_uppercase() } else { key.into() })
        }
        _ => return None,
    })
}

impl TerminalView {
    pub(super) fn key(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) {
        // AltGr types a sign, and an input method uses the keys itself while it composes.
        if event.input_preference == InputPreference::CharacterInput || !self.composing.is_empty() {
            return;
        }
        let wants_app_keys = self.terminal.look(|screen| screen.wants_app_keys());
        let Some(key) = meaning(&event.keystroke, wants_app_keys, &keys(cx)) else { return };
        cx.stop_propagation();
        match key {
            Key::Send(codes) => self.type_text(&codes, cx),
            Key::Copy => _ = self.copy(cx),
            Key::CopyOrStop => {
                if !self.copy(cx) {
                    self.type_text("\u{3}", cx);
                }
            }
            Key::Paste => self.paste(cx),
            Key::Page(pages) => self.scroll_by(f32::from(pages) * f32::from(self.grid.rows.max(2) - 1), cx),
            Key::Run(action) => (self.run.clone())(Command::Action(action), window, cx),
        }
    }
}

/// Text always goes to the cursor of the shell. So there is no text here to read or to replace, except for what
/// an input method composes.
impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let units: Vec<u16> = self.composing.encode_utf16().collect();
        let range = range.start.min(units.len())..range.end.min(units.len());
        *adjusted = Some(range.clone());
        String::from_utf16(units.get(range)?).ok()
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let end = self.composing.encode_utf16().count();
        Some(UTF16Selection { range: end..end, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.composing.is_empty()).then(|| 0..self.composing.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composing.clear();
        cx.notify();
    }

    fn replace_text_in_range(&mut self, _: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        self.composing.clear();
        if !text.is_empty() {
            self.type_text(text, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composing = text.into();
        cx.notify();
    }

    /// Where the window of an input method opens.
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (cursor, history) = self.terminal.look(|screen| (screen.cursor().unwrap_or_default(), screen.history()));
        let row = (history + cursor.row).saturating_sub(self.grid.first);
        let cell = self.grid.cell;
        let origin = self.grid.bounds.origin + point(cell.width * cursor.column as f32, cell.height * row as f32);
        Some(Bounds { origin, size: cell })
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/window/terminal/keys.rs"]
mod tests;
