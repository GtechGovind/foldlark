//! Turns a pressed key into an action of `backend_core::actions`.

use backend_core::actions::{ActionId, Focus, Found, KeyMap, Press};
use gpui::KeyDownEvent;

/// What was pressed. `None` when the key is not for us.
pub fn press_of(event: &KeyDownEvent) -> Option<Press> {
    let held = event.keystroke.modifiers;
    // AltGr types a sign, and the Windows key belongs to Windows.
    let is_ours = !(event.prefer_character_input || held.platform || held.function);
    let key = || event.keystroke.key.to_lowercase();
    is_ours.then(|| Press { ctrl: held.control, alt: held.alt, shift: held.shift, key: key() })
}

/// What this key does, after `before` when that was the first of two. `Nothing` leaves it to whatever has the keyboard.
pub fn action_for_key(event: &KeyDownEvent, before: Option<&Press>, focus: Focus, keys: &KeyMap) -> Found {
    match press_of(event).map_or(Found::Nothing, |press| keys.find(before, &press, focus)) {
        Found::Action(action) if event.is_held && !may_repeat(action) => Found::Nothing,
        Found::Waits if event.is_held => Found::Nothing,
        found => found,
    }
}

/// Holding a key must not close every tab or paste a hundred times.
fn may_repeat(action: ActionId) -> bool {
    use ActionId::*;
    matches!(
        action,
        NextTab | PreviousTab | MoveTabLeft | MoveTabRight | GoBack | GoForward | GoUp | SelectNext | SelectPrevious
    )
}

#[cfg(test)]
#[path = "../../tests/unit/app/keys.rs"]
mod tests;
