use backend_core::navigation::Place;
use gpui::{Modifiers, TestAppContext, VisualTestContext, px, size};

use super::*;
use crate::window::tests::{go, place, start};

fn fingers(at: Point<Pixels>, x: f32, y: f32, phase: TouchPhase, cx: &mut VisualTestContext) {
    let delta = ScrollDelta::Pixels(point(px(x), px(y)));
    cx.simulate_event(ScrollEvent { position: at, delta, touch_phase: phase, ..Default::default() });
}

/// Touches, moves in small steps, and lets go.
fn swipe(at: Point<Pixels>, x: f32, y: f32, cx: &mut VisualTestContext) {
    fingers(at, 0., 0., TouchPhase::Started, cx);
    for _ in 0..10 {
        fingers(at, x / 10., y / 10., TouchPhase::Moved, cx);
    }
    fingers(at, 0., 0., TouchPhase::Ended, cx);
    cx.run_until_parked();
}

fn wheel(at: Point<Pixels>, lines: f32, modifiers: Modifiers, cx: &mut VisualTestContext) {
    let delta = ScrollDelta::Lines(point(0., lines));
    cx.simulate_event(ScrollEvent { position: at, delta, modifiers, ..Default::default() });
    cx.run_until_parked();
}

#[gpui::test]
fn two_fingers_sideways_go_back_and_forward(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    cx.simulate_resize(size(px(1200.), px(800.)));
    let one = Place::Folder(folder.make("one"));
    go(&view, &folder.make("one"), cx);
    let middle = cx.debug_bounds("front").unwrap().center();
    // Not far enough: the sheet returns.
    swipe(middle, 60., 4., cx);
    assert_eq!(place(&view, cx), one);
    swipe(middle, 200., 10., cx);
    assert_eq!(place(&view, cx), Place::Home);
    // Nothing lies further back.
    swipe(middle, 300., 0., cx);
    assert_eq!(place(&view, cx), Place::Home);
    swipe(middle, -200., 0., cx);
    assert_eq!(place(&view, cx), one);
    // Up and down is for the files.
    swipe(middle, 30., 200., cx);
    assert_eq!((place(&view, cx), view.read_with(cx, |view, _| view.fan.open.end())), (one, 0.));
}

#[gpui::test]
fn scrolling_over_the_sheets_behind_opens_and_closes_them(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one/two")));
    cx.simulate_resize(size(px(1200.), px(800.)));
    let open = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.fan.open.end());
    let (behind, middle) = (cx.debug_bounds("sheet-0").unwrap(), cx.debug_bounds("front").unwrap().center());
    let behind = point(behind.center().x, behind.top() + px(10.));
    wheel(middle, 1., Modifiers::default(), cx);
    assert_eq!(open(cx), 0.);
    wheel(behind, 1., Modifiers::default(), cx);
    assert_eq!(open(cx), 1.);
    wheel(middle, -1., Modifiers::alt(), cx);
    assert_eq!(open(cx), 0.);
    wheel(middle, 1., Modifiers::alt(), cx);
    assert_eq!(open(cx), 1.);
    wheel(middle, -1., Modifiers::alt(), cx);
    swipe(behind, 2., 150., cx);
    assert_eq!(open(cx), 1.);
    swipe(behind, 2., -200., cx);
    assert_eq!(open(cx), 0.);
    // Switched off, nothing happens.
    cx.update(|_, cx| Backend::engine(cx).settings.change(|settings| settings.stack_scroll = false)).unwrap();
    wheel(behind, 1., Modifiers::default(), cx);
    assert_eq!(open(cx), 0.);
}
