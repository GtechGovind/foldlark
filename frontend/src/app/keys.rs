//! Turns a pressed key into an action of `backend_core::actions`.

use backend_core::actions::{ActionId, Focus, Shortcut, action_for};
use gpui::KeyDownEvent;

/// The action for this key. `None` leaves the key to whatever has the keyboard.
pub fn action_for_key(event: &KeyDownEvent, focus: Focus) -> Option<ActionId> {
    let held = event.keystroke.modifiers;
    // AltGr types a sign, and the Windows key belongs to Windows.
    if event.prefer_character_input || held.platform || held.function {
        return None;
    }
    let pressed = Shortcut { ctrl: held.control, alt: held.alt, shift: held.shift, key: &event.keystroke.key };
    let action = action_for(pressed, focus)?.id;
    (!event.is_held || may_repeat(action)).then_some(action)
}

/// Holding a key must not close every tab or paste a hundred times.
fn may_repeat(action: ActionId) -> bool {
    use ActionId::*;
    matches!(action, NextTab | PreviousTab | MoveTabLeft | MoveTabRight | GoBack | GoForward | GoUp)
}

#[cfg(test)]
#[path = "../../tests/unit/app/keys.rs"]
mod tests;
