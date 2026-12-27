use std::time::Duration;

use backend_core::actions::ActionId;
use gpui::TestAppContext;

use super::*;
use crate::files::tests::{Test, item, rows};

fn found(test: &mut Test) -> usize {
    test.view.read_with(test.cx, |view, _| view.pick.as_ref().unwrap().found.as_ref().map_or(0, Vec::len))
}

/// Chooses a type and a date, as the menus do.
fn choose(test: &mut Test, kind: PickKind, days: Option<i64>) {
    test.view.update(test.cx, |view, cx| {
        let bar = view.pick.as_mut().unwrap();
        (bar.kind, bar.days) = (kind, days);
        view.pick_again(cx);
    });
}

#[gpui::test]
fn names_types_and_dates_select_together(cx: &mut TestAppContext) {
    let day = Duration::from_secs(24 * 60 * 60);
    let changed = |name: &str, days: u32| Item { modified: Some(SystemTime::now() - day * days), ..item(name) };
    let all = ["cat.jpg", "dog.jpg", "cat.txt", "cats"].map(|name| changed(name, 0));
    let old = changed("cat old.jpg", 9);
    let mut test = Test::with(rows(all.into_iter().chain([old]).collect()), cx);

    test.act(ActionId::SelectMatching);
    // With nothing asked for, Enter must not select everything.
    assert_eq!(found(&mut test), 0);
    test.cx.simulate_input("cat*");
    assert_eq!(found(&mut test), 4);
    choose(&mut test, PickKind::Pictures, None);
    assert_eq!(found(&mut test), 2);
    choose(&mut test, PickKind::Pictures, Some(7));
    test.cx.simulate_keystrokes("enter");
    assert_eq!(test.selected(), ["cat.jpg"]);
    assert!(test.view.read_with(test.cx, |view, _| view.pick.is_none()));

    // The next one adds to the selection. An unfinished regex selects nothing.
    test.act(ActionId::SelectMatching);
    test.cx.simulate_input("/^do");
    test.cx.simulate_keystrokes("enter");
    assert_eq!(test.selected(), ["cat.jpg"]);
    test.cx.simulate_input("g/");
    test.cx.simulate_keystrokes("enter");
    assert_eq!(test.selected(), ["cat.jpg", "dog.jpg"]);
}

#[gpui::test]
fn escape_leaves_the_selection_and_new_rows_are_found_too(cx: &mut TestAppContext) {
    let mut test = Test::with(rows(vec![item("a.jpg"), item("b.txt")]), cx);
    test.act(ActionId::SelectAll);
    test.act(ActionId::SelectMatching);
    test.cx.simulate_input("*.jpg");
    assert_eq!(found(&mut test), 1);
    test.send(backend_engine::files::FolderEvent::Rows(rows(vec![item("a.jpg"), item("b.txt"), item("c.jpg")])));
    assert_eq!(found(&mut test), 2);
    test.cx.simulate_keystrokes("escape");
    assert!(test.view.read_with(test.cx, |view, _| view.pick.is_none()));
}
