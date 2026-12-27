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
