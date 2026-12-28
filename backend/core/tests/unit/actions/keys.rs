use super::*;
use crate::actions::Area;

fn keys(text: &str) -> Keys {
    Keys::parse(text).unwrap_or_else(|| panic!("{text}"))
}

fn user(list: &[(&str, &[&str])]) -> UserKeys {
    list.iter().map(|(name, keys)| (name.to_string(), keys.iter().map(|keys| keys.to_string()).collect())).collect()
}

fn press(map: &KeyMap, text: &str, focus: Focus) -> Found {
    let keys = keys(text);
    match &keys.then {
        None => map.find(None, &keys.first, focus),
        Some(then) => {
            assert_eq!(map.find(None, &keys.first, focus), Found::Waits, "{text}");
            map.find(Some(&keys.first), then, focus)
        }
    }
}

#[test]
fn keys_are_read_and_written_the_same_way() {
    for text in ["ctrl+shift+p", "f5", "ctrl+k ctrl+s", "g g", "ctrl++", "+", "alt+ö", "ctrl+alt+pageup", ","] {
        assert_eq!(keys(text).to_string(), text);
    }
    assert_eq!(keys("Shift+Ctrl+P").to_string(), "ctrl+shift+p");
    for wrong in ["", " ", "ctrl+", "ctrl", "a b c", "ctrl+shift", "a\u{7}", "ctrl+no-key", &"k".repeat(400)] {
        assert_eq!(Keys::parse(wrong), None, "{wrong:?}");
    }
}

#[test]
fn no_two_actions_share_their_usual_keys() {
    let map = KeyMap::default();
    for action in ACTIONS {
        for keys in usual(action.id, KeySet::default()) {
            assert_eq!(map.owners(&keys).next(), Some(action.id), "{keys} is used twice");
        }
        assert_eq!(map.of(action.id).next().cloned(), action.shortcut.map(Keys::from).or(None), "{}", action.name);
    }
}

#[test]
fn text_boxes_win() {
    let map = KeyMap::default();
    for key in EDITING.iter().chain(&["tab", "b", "1"]) {
        for held in ["", "shift+", "ctrl+", "ctrl+shift+"] {
            if held.starts_with("ctrl") && ["tab", "b", "1"].contains(key) {
                continue;
            }
            let found = press(&map, &format!("{held}{key}"), Focus::TextBox);
            assert_eq!(found, Found::Nothing, "{held}{key}");
        }
    }
    assert_eq!(press(&map, "ctrl+tab", Focus::TextBox), Found::Action(ActionId::NextTab));
    assert_eq!(press(&map, "ctrl+t", Focus::TextBox), Found::Action(ActionId::NewTab));
    assert_eq!(press(&map, "f5", Focus::TextBox), Found::Action(ActionId::Refresh));
    // Also when the user gave a letter to the window.
    let map = KeyMap::new(&user(&[("new_tab", &["t", "ctrl+c"])]), KeySet::default(), false);
    assert_eq!(press(&map, "t", Focus::TextBox), Found::Nothing);
    assert_eq!(press(&map, "ctrl+c", Focus::TextBox), Found::Nothing);
    assert_eq!(press(&map, "t", Focus::Other), Found::Action(ActionId::NewTab));
}

#[test]
fn keys_of_the_list_need_the_list() {
    let map = KeyMap::default();
    assert_eq!(press(&map, "delete", Focus::Files), Found::Action(ActionId::Delete));
    assert_eq!(press(&map, "delete", Focus::Other), Found::Nothing);
    assert_eq!(press(&map, "backspace", Focus::Files), Found::Action(ActionId::GoBack));
    assert_eq!(press(&map, "backspace", Focus::Other), Found::Action(ActionId::GoBack), "on Home");
    assert_eq!(ActionId::Delete.action().area, Area::Files);
}

#[test]
fn every_action_takes_any_key_and_any_two_keys() {
    for action in ACTIONS {
        for chosen in ["ctrl+alt+q", "ctrl+q ctrl+w", "ö", "f20"] {
            let mut own = UserKeys::new();
            KeyMap::default().give(&mut own, action.id, Some(keys(chosen)));
            let map = KeyMap::new(&own, KeySet::default(), false);
            assert_eq!(press(&map, chosen, Focus::Files), Found::Action(action.id), "{} {chosen}", action.name);
            assert_eq!(map.of(action.id).next(), Some(&keys(chosen)));
        }
    }
}

#[test]
fn taken_keys_leave_the_other_action_and_the_rest_stays() {
    let start = KeyMap::default();
    let mut own = UserKeys::new();
    // F4 is the third way to type a path.
    start.give(&mut own, ActionId::Rename, Some(keys("f4")));
    assert_eq!(own, user(&[("rename", &["f4"]), ("edit_address", &["alt+d", "ctrl+l"])]));
    let map = KeyMap::new(&own, KeySet::default(), false);
    assert_eq!(press(&map, "f4", Focus::Files), Found::Action(ActionId::Rename));
    assert_eq!(press(&map, "f2", Focus::Files), Found::Nothing);
    assert_eq!(map.of(ActionId::EditAddress).count(), 2);

    // The first of two presses can no longer be a shortcut of its own.
    let mut own = UserKeys::new();
    assert_eq!(start.owners(&keys("ctrl+k ctrl+s")).next(), Some(ActionId::ShowCommands));
    start.give(&mut own, ActionId::Pin, Some(keys("ctrl+k ctrl+s")));
    let map = KeyMap::new(&own, KeySet::default(), false);
    assert_eq!(press(&map, "ctrl+k ctrl+s", Focus::Files), Found::Action(ActionId::Pin));
    assert_eq!(map.of(ActionId::ShowCommands).next(), Some(&keys("ctrl+e")));
    assert_eq!(map.find(Some(&keys("ctrl+k").first), &keys("ctrl+j").first, Focus::Files), Found::Nothing);

    // The first press alone would take the keys of every action that starts with it.
    map.give(&mut own, ActionId::Rename, Some(keys("ctrl+k ctrl+r")));
    let map = KeyMap::new(&own, KeySet::default(), false);
    let owners: Vec<_> = map.owners(&keys("ctrl+k")).collect();
    assert!(owners.len() == 2 && owners.contains(&ActionId::Pin) && owners.contains(&ActionId::Rename));

    // Back to the usual keys leaves nothing behind in the file.
    map.give(&mut own, ActionId::Pin, None);
    assert!(!own.contains_key("pin"));
}

#[test]
fn an_action_can_be_without_keys() {
    let mut own = UserKeys::new();
    KeyMap::default().give(&mut own, ActionId::Delete, None);
    assert_eq!(own, user(&[("delete", &[])]));
    assert_eq!(KeyMap::new(&own, KeySet::default(), false).of(ActionId::Delete).count(), 0);
}

#[test]
fn a_wrong_file_never_gives_one_key_two_meanings() {
    let own = user(&[
        ("new_tab", &["ctrl+n", "nonsense+", "ctrl+n x"]),
        ("pin", &["ctrl+n"]),
        ("of_the_future", &["ctrl+w"]),
    ]);
    let map = KeyMap::new(&own, KeySet::default(), false);
    assert_eq!(press(&map, "ctrl+n", Focus::Files), Found::Action(ActionId::NewTab));
    assert_eq!(map.of(ActionId::NewWindow).count(), 0, "the user's choice wins over the usual keys");
    assert_eq!(map.of(ActionId::Pin).count(), 0);
    assert_eq!(press(&map, "ctrl+w", Focus::Files), Found::Action(ActionId::CloseTab));
    for (one, keys) in map.keys.iter().enumerate() {
        assert!(map.keys.iter().skip(one + 1).all(|other| !other.0.clashes_with(&keys.0)), "{}", keys.0);
    }
}

#[test]
fn backspace_follows_its_setting_until_an_action_gets_it() {
    let back = |own: &UserKeys, up| press(&KeyMap::new(own, KeySet::default(), up), "backspace", Focus::Files);
    let mut own = UserKeys::new();
    assert_eq!(back(&own, false), Found::Action(ActionId::GoBack));
    assert_eq!(back(&own, true), Found::Action(ActionId::GoUp));
    KeyMap::default().give(&mut own, ActionId::Delete, Some(keys("backspace")));
    assert_eq!(own.len(), 1, "going back keeps its other keys");
    assert_eq!(back(&own, true), Found::Action(ActionId::Delete));
}
