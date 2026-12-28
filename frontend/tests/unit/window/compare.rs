//! The pages that compare two folders and two files.

use backend_core::{
    actions::ActionId,
    navigation::{Place, Side, Tool},
};
use gpui::{TestAppContext, VisualTestContext, point, px};

use super::{
    tests::{go, messages, place, run, start, until},
    tests_tags::{click, hears, names, until_done},
};
use crate::app::Command;

#[gpui::test]
fn differences_are_shown_and_copied_across(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (left, right) = (folder.make(r"both\l"), folder.make(r"both\r"));
    for (path, text) in [(left.join("new.txt"), "new"), (left.join("same.txt"), "1"), (right.join("same.txt"), "1")] {
        std::fs::write(path, text).unwrap();
    }
    go(&view, left.parent().unwrap(), cx);
    // One selected item cannot be compared, and the app says so.
    let compare = || Command::Action(ActionId::Compare);
    until(cx, |cx| names(&view, cx) == 2);
    cx.simulate_keystrokes("home");
    run(&view, compare(), cx);
    assert_eq!(messages(cx), 1);
    cx.simulate_keystrokes("ctrl-a");
    run(&view, compare(), cx);
    assert_eq!(place(&view, cx), Place::Tool(Tool::Compare(left.clone(), right.clone())));
    until(cx, |cx| hears("new.txt, Only left", cx));
    assert!(!hears("same.txt", cx));
    // Nothing is chosen, so the button does nothing.
    click("tool-to-right", cx);
    assert!(!right.join("new.txt").exists());
    cx.simulate_keystrokes("space");
    click("tool-to-right", cx);
    until_done(cx, |cx| hears("No differences", cx));
    assert_eq!(std::fs::read_to_string(right.join("new.txt")).unwrap(), "new");
    assert!(left.join("new.txt").exists());
}

#[gpui::test]
fn two_texts_are_side_by_side_and_n_goes_to_the_next_difference(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    let (a, b) = (inside.join("a.txt"), inside.join("b.txt"));
    std::fs::write(&a, "one\ntwo\nthree\nfour").unwrap();
    std::fs::write(&b, "one\n2\nthree\n4").unwrap();
    let files = Place::Tool(Tool::Files(a.clone(), b.clone()));
    run(&view, Command::Go(files.clone()), cx);
    until(cx, |cx| hears("Left: two. Right: 2.", cx));
    assert!(hears("Differences: 2.", cx));
    // What is not a text says so, and the page can be read again.
    std::fs::write(&b, [0, 1, 0, 2, 0, 0, 7]).unwrap();
    run(&view, Command::Action(ActionId::Refresh), cx);
    until(cx, |cx| hears("Only texts and pictures can be shown side by side", cx));
    std::fs::write(&b, "one\ntwo\nthree\nfour").unwrap();
    click("tool-again", cx);
    until(cx, |cx| hears("No differences", cx));
    // Up leads to the folder of the files.
    run(&view, Command::Action(ActionId::GoUp), cx);
    assert_eq!(place(&view, cx), Place::Folder(inside));
}

#[gpui::test]
fn the_page_of_a_tool_gives_its_pane_back_and_backspace_leaves_it_alone(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (left, right) = (folder.make("l"), folder.make("r"));
    run(&view, Command::Action(ActionId::SplitPanes), cx);
    go(&view, &left, cx);
    let tool = Place::Tool(Tool::Compare(left.clone(), right));
    run(&view, Command::Go(tool.clone()), cx);
    cx.simulate_keystrokes("backspace");
    assert_eq!(place(&view, cx), tool, "what was typed there would be lost");
    let front = cx.debug_bounds("front").unwrap();
    let pane = cx.debug_bounds("pane-Left").unwrap();
    assert_eq!(pane.origin - front.origin, point(px(12.), px(12.)), "a tool has no head, and the corners are round");
    let side = view.read_with(cx, |view, _| view.active_panes().unwrap().active_side());
    let close = if side == Side::Left { "close-Left" } else { "close-Right" };
    click(close, cx);
    assert_eq!(place(&view, cx), Place::Folder(left));
    let front = cx.debug_bounds("front").unwrap();
    let pane = cx.debug_bounds(if side == Side::Left { "pane-Left" } else { "pane-Right" }).unwrap();
    assert!(pane.top() > front.top() + px(60.), "the head of the folder is above it");
    let is_split = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.active_panes().unwrap().is_split());
    assert!(is_split(cx));
    // A folder still goes with its pane.
    click(close, cx);
    assert!(!is_split(cx));
}

#[gpui::test]
fn in_a_split_view_only_the_bar_has_the_name_and_a_menu_the_choices(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (left, right) = (folder.make(r"both\l"), folder.make(r"both\r"));
    std::fs::write(left.join("same.txt"), "1").unwrap();
    std::fs::write(left.join("new.txt"), "1").unwrap();
    std::fs::copy(left.join("same.txt"), right.join("same.txt")).unwrap();
    run(&view, Command::Go(Place::Tool(Tool::Compare(left, right))), cx);
    until(cx, |cx| hears("new.txt, Only left", cx));
    assert!(cx.debug_bounds("tool-title").is_some());
    assert!(cx.debug_bounds("tools.show-tools.show.all").is_some());

    run(&view, Command::Action(ActionId::SplitPanes), cx);
    cx.run_until_parked();
    assert!(cx.debug_bounds("tool-title").is_none());
    assert!(cx.debug_bounds("tools.show-tools.show.all").is_none());
    click("tools.show", cx);
    cx.simulate_keystrokes("end enter");
    until(cx, |cx| hears("same.txt, Same", cx));
}

#[gpui::test]
fn a_low_pane_keeps_two_lines_and_the_buttons(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (left, right) = (folder.make("l"), folder.make("r"));
    for name in ["a", "b", "c", "d"] {
        std::fs::write(left.join(name), name).unwrap();
    }
    run(&view, Command::Go(Place::Tool(Tool::Compare(left, right))), cx);
    run(&view, Command::Action(ActionId::SplitPanes), cx);
    run(&view, Command::Action(ActionId::SplitDown), cx);
    until(cx, |cx| cx.debug_bounds("tool-rows").is_some());
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(600.)));
    cx.run_until_parked();
    let (rows, line) = (cx.debug_bounds("tool-rows").unwrap(), cx.debug_bounds("tool-line-0").unwrap());
    assert!(rows.size.height >= line.size.height * 2., "{rows:?}");
    let [to_left, to_right] = ["tool-to-left", "tool-to-right"].map(|name| cx.debug_bounds(name).unwrap());
    assert!(to_left.top() == to_right.top() && to_right.bottom() < gpui::px(600.), "{to_left:?} {to_right:?}");
}
