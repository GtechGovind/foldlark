use std::time::Duration;

use super::*;
use crate::settings::{Theme, WindowPlace};

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

fn with(theme: Theme) -> Settings {
    Settings { theme, ..Settings::default() }
}

#[test]
fn what_belongs_to_a_pc_stays_there() {
    let place = WindowPlace { left: 1, top: 2, width: 3, height: 4, maximized: false };
    let mut here = Settings { window: Some(place), start_with_windows: true, ..Settings::default() };
    let there = Settings { index_skips: vec!["D".into()], text_size: 18, ..with(Theme::Dark) };
    here.carry_in(&there.to_carry());
    assert_eq!((here.theme, here.text_size), (Theme::Dark, 18));
    assert!(here.window.is_some() && here.start_with_windows && here.index_skips.is_empty());
    // A list of names that is out of date would let a new setting of a PC travel, or an old one stay.
    let all = serde_json::to_value(Settings::default()).unwrap();
    assert!(STAYS.iter().all(|name| all.get(name).is_some()));
}

#[test]
fn values_that_cannot_be_used_leave_the_own_ones() {
    let mut here = Settings { text_size: 18, ..with(Theme::Dark) };
    let theirs = serde_json::json!({"text_size": "large", "theme": "purple", "row_height": 30, "of_the_future": [1]});
    here.carry_in(theirs.as_object().unwrap());
    assert_eq!((here.text_size, here.theme, here.row_height), (18, Theme::Dark, 30));
    assert_eq!(here.other.get("of_the_future"), Some(&serde_json::json!([1])), "kept for a newer version");
}

#[test]
fn an_export_is_told_from_any_other_file() {
    let text = serde_json::to_vec(&with(Theme::Dark).to_carry()).unwrap();
    assert!(Settings::exported(&text).is_some_and(|fields| !fields.contains_key("window")));
    for text in ["", "{}", "[]", r#"{"name": "a package"}"#, "\u{0}"] {
        assert_eq!(Settings::exported(text.as_bytes()), None, "{text}");
    }
    let mut shared = Carried::default();
    shared.save(&with(Theme::Dark), "a", at(1));
    assert!(Settings::exported(&shared.write().unwrap()).is_some_and(|fields| fields["theme"] == "dark"));
}

#[test]
fn a_later_version_wins_and_two_blind_changes_are_noticed() {
    let mut a = Carried::default();
    assert!(a.save(&with(Theme::Dark), "a", at(10)) && !a.save(&with(Theme::Dark), "a", at(11)));
    let mut b = a.clone();
    assert_eq!(b.meets(&a), Meeting::Same);
    b.save(&with(Theme::Light), "b", at(20));
    assert_eq!((b.meets(&a), a.meets(&b)), (Meeting::Ours, Meeting::Theirs));
    // Meanwhile the first PC changed something without seeing that.
    a.save(&with(Theme::Automatic), "a", at(30));
    assert_eq!(a.meets(&b), Meeting::Both { ours_is_newer: true });
    assert_eq!(b.meets(&a), Meeting::Both { ours_is_newer: false });
    a.knows(&b);
    assert_eq!(a.meets(&b), Meeting::Ours, "settled for good");
}
