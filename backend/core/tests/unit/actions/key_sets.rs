use super::*;
use crate::actions::{Found, KeyMap, Keys, Press, UserKeys};

fn map(set: KeySet) -> KeyMap {
    KeyMap::new(&UserKeys::new(), set, false)
}

#[test]
fn every_line_can_be_read_and_none_takes_from_another_line() {
    for set in KeySet::ALL {
        let mut all: Vec<(Keys, ActionId)> = Vec::new();
        for (id, keys) in set.lines() {
            assert_eq!(set.lines().iter().filter(|(other, _)| other == id).count(), 1, "{set:?} {id:?}");
            for keys in *keys {
                let keys = Keys::parse(keys).unwrap_or_else(|| panic!("{set:?} {keys}"));
                // Such a press would come as the sign that Shift makes of it.
                let is_sign =
                    |press: &Press| press.shift && !press.key.starts_with(|key: char| key.is_ascii_alphabetic());
                assert!(!keys.presses().any(is_sign), "{set:?} {keys}");
                let other = all.iter().find(|(other, _)| other.clashes_with(&keys));
                assert!(other.is_none(), "{set:?} {keys} {other:?}");
                all.push((keys, *id));
            }
        }
    }
}

#[test]
fn a_line_wins_over_our_own_keys() {
    let find = |set, keys: &str| map(set).find(None, &Keys::parse(keys).unwrap().first, crate::actions::Focus::Files);
    assert_eq!(find(KeySet::TotalCommander, "f5"), Found::Action(CopyToOtherPane));
    assert_eq!(find(KeySet::TotalCommander, "tab"), Found::Action(SwitchPane));
    assert_eq!(find(KeySet::Finder, "enter"), Found::Action(Rename));
    assert_eq!(find(KeySet::Finder, "ctrl+1"), Found::Action(ViewIcons));
    assert_eq!(find(KeySet::Vim, "j"), Found::Action(SelectNext));
    assert_eq!(find(KeySet::Vim, "g"), Found::Waits);
    assert_eq!(find(KeySet::FileExplorer, "ctrl+t"), Found::Action(NewTab));
}

#[test]
fn letters_of_vim_never_reach_a_text_box() {
    let map = map(KeySet::Vim);
    for key in ["j", "g", "d", "/", "u"] {
        let press = Press { ctrl: false, alt: false, shift: false, key: key.into() };
        assert_eq!(map.find(None, &press, crate::actions::Focus::TextBox), Found::Nothing);
    }
}

#[test]
fn own_keys_come_on_top_of_a_set_and_go_back_to_it() {
    let set = KeySet::TotalCommander;
    let mut user = UserKeys::new();
    map(set).give(&mut user, Refresh, Keys::parse("f5"));
    let changed = KeyMap::new(&user, set, false);
    assert_eq!(changed.owners(&Keys::parse("f5").unwrap()).next(), Some(Refresh));
    assert_eq!(changed.of(CopyToOtherPane).count(), 0);
    changed.give(&mut user, CopyToOtherPane, Keys::parse("f5"));
    KeyMap::new(&user, set, false).give(&mut user, Refresh, Keys::parse("ctrl+r"));
    assert_eq!(user, UserKeys::new(), "what the set has anyway needs no line in the file");
}
