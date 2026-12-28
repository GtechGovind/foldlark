//! The page that keeps two folders the same.

use backend_core::{
    actions::ActionId,
    navigation::{Place, Tool},
};
use gpui::TestAppContext;

use super::{
    tests::{place, run, start, until},
    tests_tags::{click, hears, until_done},
};
use crate::app::Command;

#[gpui::test]
fn every_change_is_shown_and_nothing_happens_before_the_button(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (left, right) = (folder.make("l"), folder.make("r"));
    std::fs::write(left.join("a.txt"), "a").unwrap();
    std::fs::write(right.join("b.txt"), "b").unwrap();
    let page = Place::Tool(Tool::Sync(left.clone(), right.clone()));
    run(&view, Command::Go(page.clone()), cx);
    // One way: what only the right side has would go.
    until(cx, |cx| hears("b.txt, Delete right", cx) && hears("a.txt, Copy to right", cx));
    assert!(hears("Copy: 1. To copy: 1 bytes. Delete: 1.", cx));
    click("tools.sync.way-tools.sync.both_ways", cx);
    until(cx, |cx| hears("b.txt, Copy to left", cx));
    assert!(!left.join("b.txt").exists() && !right.join("a.txt").exists());
    // A small window has less room for the sizes and dates, never for the names.
    for (width, height) in [(1200., 800.), (640., 400.)] {
        cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(height)));
        cx.run_until_parked();
        let (name, line) = (cx.debug_bounds("tool-name").unwrap(), cx.debug_bounds("tool-line-1").unwrap());
        assert!(name.size.width >= gpui::px(110.) && line.right() <= gpui::px(width), "{name:?} in {line:?}");
        assert!(cx.debug_bounds("tool-right-1").unwrap().right() <= line.right());
    }
    // Space leaves a file alone, and an arrow chooses the side that changes. A click brings the keyboard to the list.
    click("tool-leave-1", cx);
    assert!(hears("b.txt, Stays as it is", cx));
    cx.simulate_keystrokes("left");
    assert!(hears("b.txt, Copy to left", cx));
    cx.simulate_keystrokes("home space");
    assert!(hears("a.txt, Stays as it is", cx));
    cx.simulate_keystrokes("right");
    assert!(hears("a.txt, Copy to right", cx));
    click("tool-run", cx);
    until_done(cx, |cx| hears("Both folders are the same", cx));
    assert!(left.join("b.txt").exists() && right.join("a.txt").exists());

    // An empty side is not taken for deleted files.
    std::fs::remove_file(right.join("a.txt")).unwrap();
    std::fs::remove_file(right.join("b.txt")).unwrap();
    run(&view, Command::Action(ActionId::Refresh), cx);
    until(cx, |cx| hears("The right folder is empty now", cx));
    click("tool-anew", cx);
    until(cx, |cx| hears("a.txt, Copy to right", cx));
    assert!(left.join("a.txt").exists());
    assert_eq!(place(&view, cx), page);
}
