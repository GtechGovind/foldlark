use super::*;
use std::collections::HashSet;

#[test]
fn every_action_has_its_own_name_and_can_be_found() {
    let mut names = HashSet::new();
    for action in ACTIONS {
        assert!(action.name.len() > "action.".len() && action.name.starts_with("action."), "{:?}", action.id);
        assert!(names.insert(action.name), "{} is used twice", action.name);
        assert_eq!(action.id.action().id, action.id);
        assert_eq!(action_named(action.short_name()).unwrap().id, action.id);
    }
}

#[test]
fn an_action_can_be_named_in_a_terminal() {
    for name in ["copy_path", "copy-path", "Copy_Path"] {
        assert_eq!(action_named(name).unwrap().id, ActionId::CopyPath);
    }
    for name in ["", "action.copy_path", "copy path", "no_such_action"] {
        assert!(action_named(name).is_none());
    }
}

#[test]
fn no_two_actions_share_a_shortcut_in_the_same_place() {
    // The file list also has the shortcuts of the window, so together they must differ.
    for action in ACTIONS {
        if let Some(shortcut) = action.shortcut {
            let found = action_for(shortcut, Focus::Files).unwrap();
            assert_eq!(found.id, action.id, "{shortcut:?} is used twice");
        }
    }
    for (shortcut, id) in ALSO {
        assert_eq!(action_for(shortcut.unwrap(), Focus::Files).unwrap().id, *id, "{shortcut:?} is used twice");
    }
}

#[test]
fn text_boxes_win() {
    let editing_keys = ["a", "c", "v", "x", "y", "z", "left", "right", "up", "down", "home", "end"];
    let editing_keys = editing_keys.iter().chain(&["backspace", "delete", "enter", "escape", "space", "tab"]);
    for &key in editing_keys {
        for (ctrl, shift) in [(false, false), (true, false), (false, true), (true, true)] {
            let tab_switch = key == "tab" && ctrl;
            let pressed = Shortcut { ctrl, alt: false, shift, key };
            assert!(tab_switch || action_for(pressed, Focus::TextBox).is_none(), "{pressed:?}");
        }
    }
    // No action for the window is a letter that can be typed.
    for shortcut in ACTIONS.iter().filter(|a| a.area == Area::Window).filter_map(|a| a.shortcut) {
        assert!(shortcut.ctrl || shortcut.alt || shortcut.key.starts_with('f') && shortcut.key.len() > 1);
    }
    let delete = Shortcut { ctrl: false, alt: false, shift: false, key: "delete" };
    assert_eq!(action_for(delete, Focus::Files).unwrap().id, ActionId::Delete);
    assert!(action_for(delete, Focus::Other).is_none());
    let backspace = Shortcut { key: "backspace", ..delete };
    assert_eq!(action_for(backspace, Focus::Files).unwrap().id, ActionId::GoBack);
    assert_eq!(action_for(backspace, Focus::Other).unwrap().id, ActionId::GoBack, "on Home");
    let new_tab = Shortcut { ctrl: true, key: "t", ..delete };
    assert_eq!(action_for(new_tab, Focus::TextBox).unwrap().id, ActionId::NewTab);
}

#[test]
fn shortcuts_exist_on_us_german_and_indian_keyboards() {
    let named =
        ["left", "right", "up", "down", "home", "pageup", "pagedown", "tab", "enter", "escape", "space", "delete"];
    for shortcut in ACTIONS.iter().filter_map(|action| action.shortcut) {
        let key = shortcut.key;
        let letter = key.len() == 1 && key.chars().all(|c| c.is_ascii_lowercase());
        let plain_sign = !shortcut.shift && (key == "," || matches!(key.as_bytes(), [b'1'..=b'9']));
        let function_key = key.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok());
        assert!(letter || plain_sign || function_key || named.contains(&key), "{key}");
        // German and Indian keyboards type signs such as @ with AltGr, which arrives as Ctrl and Alt.
        assert!(!(shortcut.ctrl && shortcut.alt), "{key}");
    }
}
