//! Waiting for a folder: placeholders, a slow place, and stopping.

use std::time::Duration;

use backend_engine::files::FolderEvent;
use gpui::{ScrollDelta, ScrollEvent, TestAppContext, point};

use super::tests::{Test, TestFolder, many, named};
use super::*;

/// A pane whose folder never answers by itself.
fn waiting(cx: &mut TestAppContext) -> Test<'_> {
    let mut test = Test::with(Rows::default(), cx);
    test.send(FolderEvent::Rows(Rows { is_loading: true, ..Rows::default() }));
    test
}

impl Test<'_> {
    fn pass(&mut self, milliseconds: u64) {
        self.cx.executor().advance_clock(Duration::from_millis(milliseconds));
        self.cx.run_until_parked();
    }

    fn state(&mut self) -> State {
        self.view.read_with(self.cx, |view, _| view.state.clone())
    }
}

#[gpui::test]
fn placeholders_come_after_a_moment_and_go_with_the_folder(cx: &mut TestAppContext) {
    let mut test = waiting(cx);
    test.pass(50);
    assert_eq!(test.view.read_with(test.cx, |view, _| view.drawn_lines()), 0);
    test.pass(60);
    assert!(test.view.read_with(test.cx, |view, _| view.drawn_lines()) > 5);
    test.send(FolderEvent::Rows(Rows { is_loading: true, ..many(20) }));
    test.pass(2000);
    let (facts, lines) = test.view.read_with(test.cx, |view, _| (view.facts(), view.drawn_lines()));
    assert_eq!((facts.shown, facts.is_loading, facts.waited), (20, true, Some(2)));
    assert!(lines > 25);
    test.send(FolderEvent::Rows(many(30)));
    let (facts, lines) = test.view.read_with(test.cx, |view, _| (view.facts(), view.drawn_lines()));
    assert_eq!((facts.is_loading, facts.waited, lines), (false, None, 31));
    // Nothing goes on counting.
    test.pass(3000);
    assert_eq!(test.state(), State::Ready);
}

#[gpui::test]
fn a_slow_place_can_be_stopped_or_waited_for(cx: &mut TestAppContext) {
    let mut test = waiting(cx);
    test.pass(100);
    (0..4).for_each(|_| test.pass(1000));
    assert!(!test.view.read_with(test.cx, |view, _| view.has_message()));
    test.pass(1000);
    assert!(test.view.read_with(test.cx, |view, _| view.has_message()));
    test.view.update(test.cx, |view, _| view.is_patient = true);
    assert!(!test.view.read_with(test.cx, |view, _| view.has_message()));
    test.view.update_in(test.cx, |view, window, cx| view.stop(window, cx));
    assert_eq!(test.state(), State::Failed { code: "stopped", above: None });
}

#[gpui::test]
fn stopping_keeps_what_is_here(cx: &mut TestAppContext) {
    let mut test = waiting(cx);
    test.send(FolderEvent::Rows(Rows { is_loading: true, ..named(&["a.txt"]) }));
    test.view.update_in(test.cx, |view, window, cx| view.stop(window, cx));
    assert_eq!(test.shown(), ["a.txt"]);
    assert_eq!(test.state(), State::Ready);
}

#[gpui::test]
fn a_stopped_folder_is_read_again_for_another_order(cx: &mut TestAppContext) {
    let folder = TestFolder::new(&["a.txt", "b.txt"]);
    let mut test = Test::at(Place::Folder(folder.0.clone()), cx);
    test.until("rows", |view| view.state == State::Ready);
    test.view.update_in(test.cx, |view, window, cx| view.stop(window, cx));
    test.act(backend_core::actions::ActionId::SortByName);
    test.until("the other order", |view| crate::files::tests::names(view) == ["b.txt", "a.txt"]);
}

#[gpui::test]
fn an_open_folder_draws_nothing_by_itself(cx: &mut TestAppContext) {
    let mut test = Test::with(many(100), cx);
    test.pass(1000);
    let drawn = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = drawn.clone();
    let _watch = test.cx.update(|_, cx| cx.observe(&test.view, move |_, _| count.set(count.get() + 1)));
    (0..20).for_each(|_| test.pass(500));
    assert_eq!(drawn.get(), 0);
}

#[gpui::test]
fn fingers_that_move_sideways_do_not_scroll_the_rows(cx: &mut TestAppContext) {
    let test = Test::with(many(1000), cx);
    let mut scroll = |x: f32, y: f32| {
        test.cx.simulate_event(ScrollEvent {
            position: point(px(300.), px(300.)),
            delta: ScrollDelta::Pixels(point(px(x), px(y))),
            ..ScrollEvent::default()
        });
        test.view.read_with(test.cx, |view, _| view.scrolled())
    };
    assert_eq!(scroll(-200., 0.), 0.);
    assert_eq!(scroll(0., -200.), 200.);
}
