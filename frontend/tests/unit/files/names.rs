//! Many columns of names, a second sort, and groups that fold.

use std::time::{Duration, Instant};

use backend_core::{
    actions::ActionId,
    items::{Column, Common, SortBy},
    settings::ViewAs,
};
use gpui::{Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, point};

use super::tests::{Test, TestFolder, many, names};
use super::*;

/// 1000 names, 20 lines down in a pane of 600.
fn columns(cx: &mut TestAppContext) -> Test<'_> {
    let mut test = Test::with(many(1000), cx);
    test.act(ActionId::ViewNames);
    test
}

fn focused(test: &mut Test) -> Option<usize> {
    test.view.read_with(test.cx, |view, _| view.selection.focused_row(&view.rows.visible))
}

#[gpui::test]
fn names_go_down_and_then_on_to_the_right(cx: &mut TestAppContext) {
    let mut test = columns(cx);
    let (down, icons) = test.view.read_with(test.cx, |view, _| (view.lines_down(), view.icons()));
    assert!(down > 10 && icons.is_none(), "{down}");
    test.cx.simulate_keystrokes("home right right down");
    assert_eq!(focused(&mut test), Some(2 * down + 1));
    test.cx.simulate_keystrokes("left");
    assert_eq!(focused(&mut test), Some(down + 1));
    test.cx.simulate_keystrokes("end");
    let (scrolled, most) = test
        .view
        .read_with(test.cx, |view, _| (view.scrolled(), f32::from(view.scroll.0.borrow().base_handle.max_offset().x)));
    assert_eq!(focused(&mut test), Some(999));
    assert!(scrolled > 5000. && scrolled <= most + 20., "{scrolled} {most}");
    test.cx.simulate_keystrokes("home");
    assert_eq!(test.view.read_with(test.cx, |view, _| view.scrolled()), 0.);
}

#[gpui::test]
fn the_wheel_moves_the_columns_sideways(cx: &mut TestAppContext) {
    let mut test = columns(cx);
    assert!(test.view.read_with(test.cx, |view, _| view.can_scroll_sideways(-9.) && !view.can_scroll_sideways(9.)));
    let delta = ScrollDelta::Lines(point(0., -10.));
    test.cx.simulate_event(ScrollEvent { position: point(px(300.), px(300.)), delta, ..ScrollEvent::default() });
    assert!(test.view.read_with(test.cx, |view, _| view.scrolled() > 50. && view.can_scroll_sideways(9.)));
    // Back in the list, the same item is on top.
    let first = test.view.read_with(test.cx, |view, _| view.rows_from(view.first_line(view.scrolled())).start);
    test.act(ActionId::ViewDetails);
    let now = test.view.read_with(test.cx, |view, _| view.rows_from(view.first_line(view.scrolled())).start);
    assert_eq!((now, first % 10), (first, 0));
}

#[gpui::test]
fn clicks_and_the_box_find_names_in_other_columns(cx: &mut TestAppContext) {
    let mut test = columns(cx);
    let (down, high, top) =
        test.view.read_with(test.cx, |view, _| (view.lines_down(), view.line_height(), view.list_bounds().origin.y));
    let at = |column: usize, line: usize| {
        point(px(60. + column as f32 * (sizes::NAMES_WIDTH + sizes::NAMES_GAP)), top + px(high * (line as f32 + 0.5)))
    };
    test.cx.simulate_click(at(1, 2), Modifiers::none());
    assert_eq!(focused(&mut test), Some(down + 2));
    test.cx.simulate_click(at(2, 0), Modifiers::control());
    assert_eq!(test.selected().len(), 2);
    // From the room between two columns.
    let between = at(1, 1) + point(px(sizes::NAMES_WIDTH - 60. + 10. + 4.), px(0.));
    test.cx.simulate_mouse_down(between, MouseButton::Left, Modifiers::none());
    test.cx.simulate_mouse_move(at(2, 3), MouseButton::Left, Modifiers::none());
    let boxed = test.selected();
    test.cx.simulate_mouse_up(at(2, 3), MouseButton::Left, Modifiers::none());
    let expected: Vec<_> = (1..4).map(|line| format!("photo {:06}.jpg", 2 * down + line)).collect();
    assert_eq!(boxed, expected);
}

#[gpui::test]
fn shift_adds_a_second_column_to_the_order(cx: &mut TestAppContext) {
    let mut test = Test::with(many(3), cx);
    let order = |test: &mut Test| test.view.read_with(test.cx, |view, _| view.look.order);
    test.act(ActionId::SortByType);
    test.view.update(test.cx, |view, cx| view.sort_then_by(SortBy::Date, cx));
    assert_eq!(order(&mut test).then, Some(Column { by: SortBy::Date, descending: true }));
    test.view.update(test.cx, |view, cx| view.sort_then_by(SortBy::Date, cx));
    assert_eq!(order(&mut test).then, Some(Column { by: SortBy::Date, descending: false }));
    test.view.update(test.cx, |view, cx| view.sort_then_by(SortBy::Type, cx));
    let both = order(&mut test);
    assert_eq!((both.by, both.descending, both.then.is_some()), (SortBy::Type, true, true));
    test.act(ActionId::SortByName);
    assert_eq!(order(&mut test).then, None);
}

#[gpui::test]
fn every_group_folds_and_unfolds(cx: &mut TestAppContext) {
    let folder = TestFolder::new(&["a.jpg", "b.jpg", "c.txt", "d.txt", "e.xyz"]);
    let mut test = Test::at(Place::Folder(folder.0.clone()), cx);
    test.until("rows", |view| view.state == State::Ready);
    test.act(ActionId::GroupByType);
    test.until("groups", |view| view.rows.groups.len() == 3);
    test.act(ActionId::SelectAll);
    // The title of the first group.
    test.click(0, Modifiers::none());
    test.until("a folded group", |view| names(view) == ["c.txt", "d.txt", "e.xyz"]);
    let (count, lines) = test.view.read_with(test.cx, |view, _| (view.facts().shown, view.line_count()));
    assert_eq!((count, lines), (5, 6), "the items are only out of sight");
    test.cx.simulate_keystrokes("home");
    assert_eq!(test.selected(), ["c.txt"]);
    test.act(ActionId::FoldGroups);
    test.until("all folded", |view| view.rows.visible.is_empty());
    assert!(test.view.read_with(test.cx, |view, _| !view.has_message() && view.line_count() == 3));
    test.cx.simulate_keystrokes("down end pagedown");
    test.act(ActionId::FoldGroups);
    test.until("all open", |view| view.rows.visible.len() == 5);
    let first = test.view.read_with(test.cx, |view, _| view.rows.groups[0].common.clone());
    assert_eq!(first, Common::Kind(words::Kind::Image));
    test.act(ActionId::GroupByType);
    test.until("no groups", |view| view.rows.groups.is_empty());
}

/// The time counts only for a release build, as in `show.rs`.
#[gpui::test]
fn a_frame_of_100_000_names_is_quick(cx: &mut TestAppContext) {
    let mut test = Test::with(many(100_000), cx);
    test.act(ActionId::ViewNames);
    assert_eq!(test.view.read_with(test.cx, |view, _| view.view_as), ViewAs::Names);
    let mut slowest = Duration::ZERO;
    for step in 0..60_u16 {
        test.view.update(test.cx, |view, cx| {
            view.scroll_to(f32::from(step) * 1000.);
            cx.notify();
        });
        let started = Instant::now();
        test.cx.update(|window, cx| window.draw(cx).clear(cx));
        slowest = slowest.max(started.elapsed());
    }
    println!("slowest frame: {slowest:?}");
    assert!(cfg!(debug_assertions) || slowest < Duration::from_millis(16));
}
