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
mod tests {
    use super::*;
    use gpui::Keystroke;

    fn key(keys: &'static str) -> KeyDownEvent {
        KeyDownEvent { keystroke: Keystroke::parse(keys).unwrap(), is_held: false, prefer_character_input: false }
    }

    #[test]
    fn keys_become_actions_and_text_boxes_win() {
        for (keys, action) in [
            ("ctrl-t", ActionId::NewTab),
            ("ctrl-shift-p", ActionId::SplitPanes),
            ("alt-left", ActionId::GoBack),
            ("f6", ActionId::SwitchPane),
            ("ctrl-,", ActionId::OpenSettings),
            ("ctrl-tab", ActionId::NextTab),
            ("ctrl-shift-pageup", ActionId::MoveTabLeft),
        ] {
            assert_eq!(action_for_key(&key(keys), Focus::TextBox), Some(action), "{keys}");
        }
        assert_eq!(action_for_key(&key("delete"), Focus::Files), Some(ActionId::Delete));
        assert_eq!(action_for_key(&key("delete"), Focus::TextBox), None);
        assert_eq!(action_for_key(&key("ctrl-c"), Focus::TextBox), None);
    }

    #[test]
    fn altgr_the_windows_key_and_held_keys_do_nothing_by_mistake() {
        let altgr = KeyDownEvent { prefer_character_input: true, ..key("ctrl-w") };
        assert_eq!(action_for_key(&altgr, Focus::Files), None);
        assert_eq!(action_for_key(&key("cmd-ctrl-w"), Focus::Files), None);
        let held = |keys: &'static str| KeyDownEvent { is_held: true, ..key(keys) };
        assert_eq!(action_for_key(&held("ctrl-w"), Focus::Files), None);
        assert_eq!(action_for_key(&held("ctrl-tab"), Focus::Files), Some(ActionId::NextTab));
    }
}
