use super::*;
use std::collections::HashSet;

#[test]
fn every_action_has_its_own_name_and_can_be_found() {
    let mut names = HashSet::new();
    for action in ACTIONS {
        assert!(action.name.len() > "action.".len() && action.name.starts_with("action."), "{:?}", action.id);
        assert!(names.insert(action.name), "{} is used twice", action.name);
        assert_eq!(action.id.action().id, action.id);
        assert_eq!(ActionId::named(action.id.name()), Some(action.id));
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
fn no_usual_key_of_the_window_can_be_typed() {
    for shortcut in ACTIONS.iter().filter(|a| a.area == Area::Window).filter_map(|a| a.shortcut) {
        assert!(shortcut.ctrl || shortcut.alt || shortcut.key.starts_with('f') && shortcut.key.len() > 1);
    }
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
