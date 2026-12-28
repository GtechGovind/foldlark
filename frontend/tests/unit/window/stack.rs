use std::time::Duration;

use backend_core::navigation::Place;
use gpui::{Modifiers, TestAppContext, VisualTestContext, px, size};

use super::*;
use crate::window::tests::{place, start, until};

#[test]
fn the_nearest_folder_has_a_sheet_of_its_own() {
    let lines = |path: &str, is_small| lines(&Place::Folder(path.into()), is_small);
    let paths = |all: &[&str]| all.iter().map(ItemPath::from).collect::<Vec<_>>();
    assert!(lines(r"D:\", false).is_empty());
    assert_eq!(lines(r"D:\a", false), [paths(&[r"D:\"])]);
    assert_eq!(lines(r"D:\a\b", false), [paths(&[r"D:\"]), paths(&[r"D:\a"])]);
    assert_eq!(lines(r"D:\a\b\c", false), [paths(&[r"D:\", r"D:\a"]), paths(&[r"D:\a\b"])]);
    assert_eq!(lines(r"D:\a\b", true), [paths(&[r"D:\", r"D:\a"])]);
    assert!(super::lines(&Place::Home, false).is_empty());
}

#[test]
fn a_long_line_keeps_its_first_and_last_two() {
    let names = |many: usize| vec!["Folder".to_string(); many];
    assert_eq!((left_out(&names(4), 1000.), left_out(&names(5), 1000.)), (0, 2));
    assert_eq!(left_out(&names(9), 1000.), 6);
    assert_eq!(left_out(&names(4), 200.), 1);
    // Two always stay.
    assert_eq!(left_out(&names(2), 50.), 0);
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..30 {
        // The test screen shows no frames by itself.
        cx.update(|window, _| window.refresh());
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn the_sheets_slide_apart_show_their_folders_and_lead_there(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one/two/three")));
    folder.make("one/other");
    cx.simulate_resize(size(px(1200.), px(800.)));
    let closed = cx.debug_bounds("front").unwrap().top();
    cx.update(|_, cx| view.update(cx, |view, cx| view.open_fan(cx)));
    let one = folder.0.join("one");
    until(cx, |cx| view.read_with(cx, |view, _| view.fan.lists.contains_key(&one.join("two"))));
    settle(cx);
    assert!(cx.debug_bounds("front").unwrap().top() > closed + px(60.));
    // The sheet right behind is "two", and its only folder is the open one.
    let row = cx.debug_bounds("fan-1-0").unwrap();
    assert!(row.bottom() <= cx.debug_bounds("front").unwrap().top(), "{row:?}");
    cx.update(|_, cx| view.update(cx, |view, cx| view.close_fan(cx)));
    settle(cx);
    assert_eq!(cx.debug_bounds("front").unwrap().top(), closed);
    // A click on the free part of a sheet behind goes to it.
    let sheet = cx.debug_bounds("sheet-1").unwrap();
    cx.simulate_click(gpui::point(sheet.right() - px(60.), sheet.top() + px(12.)), Modifiers::default());
    until(cx, |cx| place(&view, cx) == Place::Folder(one.join("two")));
}

#[gpui::test]
fn a_key_opens_the_stack_and_escape_closes_it(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one/two/three")));
    let is_open = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.fan.open.end() > 0.);
    cx.simulate_keystrokes("alt-down");
    assert!(is_open(cx));
    // The place stays, and only the sheets close.
    cx.simulate_keystrokes("escape");
    assert!(!is_open(cx));
    assert_eq!(place(&view, cx), Place::Folder(folder.0.join("one/two/three")));
    cx.simulate_keystrokes("alt-down alt-down");
    assert!(!is_open(cx), "the same key closes it");
}

#[gpui::test]
fn a_sheet_says_why_its_folders_cannot_be_read(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one/two/three")));
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.update(|_, cx| view.update(cx, |view, cx| view.open_fan(cx)));
    until(cx, |cx| view.read_with(cx, |view, _| view.fan.lists.len() == 2));
    assert!(cx.debug_bounds("fan-problem-1").is_none());
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.fan.lists.insert(folder.0.join("one/two"), Err("access_denied"));
            cx.notify();
        });
    });
    settle(cx);
    let problem = cx.debug_bounds("fan-problem-1").unwrap();
    assert!(problem.bottom() <= cx.debug_bounds("front").unwrap().top(), "{problem:?}");
}

#[gpui::test]
fn every_size_of_the_window_keeps_the_sheets_inside(cx: &mut TestAppContext) {
    let (_folder, _view, cx) = start(cx, |folder| Place::Folder(folder.make("a long name/another long name/the end")));
    for (width, height) in [(640., 400.), (760., 640.), (899., 700.), (900., 700.), (2560., 1400.)] {
        cx.simulate_resize(size(px(width), px(height)));
        cx.run_until_parked();
        let front = cx.debug_bounds("front").unwrap();
        assert!(front.right() < px(width) && front.bottom() < px(height), "{front:?}");
        assert!(front.size.height > px(height * 0.5) && front.size.width > px(width * 0.6), "{front:?}");
        assert!(cx.debug_bounds("sheet-0").unwrap().bottom() <= front.bottom());
    }
}
