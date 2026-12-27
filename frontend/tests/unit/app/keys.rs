use super::*;
use gpui::Keystroke;

fn key(keys: &'static str) -> KeyDownEvent {
    KeyDownEvent { keystroke: Keystroke::parse(keys).unwrap(), is_held: false, prefer_character_input: false }
}

fn find(event: &KeyDownEvent, focus: Focus) -> Found {
    action_for_key(event, None, focus, &KeyMap::default())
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
        assert_eq!(find(&key(keys), Focus::TextBox), Found::Action(action), "{keys}");
    }
    assert_eq!(find(&key("delete"), Focus::Files), Found::Action(ActionId::Delete));
    assert_eq!(find(&key("delete"), Focus::TextBox), Found::Nothing);
    assert_eq!(find(&key("ctrl-c"), Focus::TextBox), Found::Nothing);
}

#[test]
fn altgr_the_windows_key_and_held_keys_do_nothing_by_mistake() {
    let altgr = KeyDownEvent { prefer_character_input: true, ..key("ctrl-w") };
    assert_eq!(find(&altgr, Focus::Files), Found::Nothing);
    assert_eq!(find(&key("cmd-ctrl-w"), Focus::Files), Found::Nothing);
    let held = |keys: &'static str| KeyDownEvent { is_held: true, ..key(keys) };
    assert_eq!(find(&held("ctrl-w"), Focus::Files), Found::Nothing);
    assert_eq!(find(&held("ctrl-tab"), Focus::Files), Found::Action(ActionId::NextTab));
}
