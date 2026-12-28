use super::*;
use std::cell::Cell;
use windows::{
    Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, MF_CHECKED, MF_GRAYED, MF_OWNERDRAW, MF_POPUP, MF_SEPARATOR,
        MF_STRING,
    },
    core::w,
};

fn choice(number: u32, label: &str) -> Choice {
    Choice::Classic { class: "test".into(), number, label: label.into() }
}

#[test]
fn a_menu_becomes_entries() {
    let filled = Cell::new(0);
    let entries = unsafe {
        let (menu, below) = (CreatePopupMenu().unwrap(), CreatePopupMenu().unwrap());
        AppendMenuW(menu, MF_SEPARATOR, 0, None).unwrap();
        AppendMenuW(menu, MF_STRING, 5, w!("&Pack\tCtrl+P")).unwrap();
        AppendMenuW(menu, MF_SEPARATOR, 0, None).unwrap();
        AppendMenuW(menu, MF_SEPARATOR, 0, None).unwrap();
        AppendMenuW(menu, MF_STRING | MF_GRAYED | MF_CHECKED, 6, w!("Two")).unwrap();
        AppendMenuW(menu, MF_OWNERDRAW, 7, None).unwrap();
        AppendMenuW(menu, MF_POPUP, below.0 as usize, w!("More")).unwrap();
        AppendMenuW(menu, MF_POPUP, CreatePopupMenu().unwrap().0 as usize, w!("Empty")).unwrap();
        // This one fills its list only when it opens.
        let fill = |list, at| {
            filled.set(filled.get() + 1);
            if at == 6 {
                AppendMenuW(list, MF_STRING, 8, w!("Inside")).unwrap();
            }
        };
        let entries = read(menu, &fill, &choice);
        DestroyMenu(menu).unwrap();
        entries
    };
    let labels: Vec<_> = entries.iter().map(|entry| (entry.label.as_str(), entry.starts_group)).collect();
    assert_eq!(labels, [("Pack", false), ("Two", true), ("More", false)]);
    assert!(entries[1].is_blocked && entries[1].is_checked);
    assert_eq!(entries[2].below[0].choice, choice(8, "Inside"));
    assert_eq!(filled.get(), 2);

    assert_eq!(find(&entries, 5, "Pack").unwrap().label, "Pack");
    assert_eq!(find(&entries, 99, "Inside").unwrap().choice, choice(8, "Inside"));
    assert!(find(&entries, 5, "Delete everything").is_none());
    assert!(find(&entries, 6, "Two").is_none(), "a greyed-out entry must not run");
}

#[test]
fn an_endless_menu_ends() {
    let entries = unsafe {
        let menu = CreatePopupMenu().unwrap();
        for number in 0..300 {
            AppendMenuW(menu, MF_STRING, number, w!("Again")).unwrap();
        }
        let entries = read(menu, &|_, _| {}, &choice);
        DestroyMenu(menu).unwrap();
        entries
    };
    assert_eq!(entries.len(), MOST_ENTRIES);
}

#[test]
fn labels_lose_their_marks() {
    let cases = [
        ("Open Git Ba&sh here", Some("Open Git Bash here")),
        ("Salt && pepper", Some("Salt & pepper")),
        ("コピー(&C)", Some("コピー")),
        ("Name\twith keys", Some("Name")),
        ("two\nlines", Some("two lines")),
        ("  ", None),
        ("&", None),
    ];
    for (label, wanted) in cases {
        assert_eq!(clean(label).as_deref(), wanted, "{label}");
    }
    assert_eq!(clean(&"ä".repeat(1000)).unwrap().chars().count(), LONGEST_LABEL);
}
