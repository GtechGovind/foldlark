use gpui::{Modifiers, MouseButton, TestAppContext};

use super::*;
use crate::files::tests::{Test, named};

/// The place of a row in the window.
fn at(test: &mut Test, row: usize) -> Point<Pixels> {
    let view = test.view.clone();
    view.read_with(test.cx, |view, _| {
        let bounds = view.list_bounds();
        // From the top until this row is there.
        (0..600)
            .map(|y| point(bounds.left() + px(200.), bounds.top() + px(y as f32)))
            .find(|at| view.row_at(*at).is_some_and(|(found, _)| found == row))
            .unwrap()
    })
}

fn moves(test: &mut Test, at: Point<Pixels>, is_pen: bool) {
    test.view.update(test.cx, |view, cx| view.pen_moved(at, is_pen, cx));
}

fn passes(test: &mut Test, time: Duration) -> bool {
    test.cx.executor().advance_clock(time);
    test.cx.run_until_parked();
    test.cx.debug_bounds("pen-card").is_some()
}

#[gpui::test]
fn a_resting_pen_shows_a_card_and_a_mouse_never_does(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "b.txt"]), cx);
    let (first, second) = (at(&mut test, 0), at(&mut test, 1));
    moves(&mut test, first, false);
    assert!(!passes(&mut test, REST * 2));

    moves(&mut test, first, true);
    assert!(!passes(&mut test, REST / 2));
    // It moves on before it rests, so the time begins anew.
    moves(&mut test, second, true);
    assert!(!passes(&mut test, REST * 3 / 4));
    assert!(passes(&mut test, REST / 2));
    let name = |view: &FolderView| view.pointer.pen.card.as_ref().map(|card| card.name.clone());
    assert_eq!(test.view.read_with(test.cx, |view, _| name(view)).unwrap(), "b.txt");
    // Small moves over the same item change nothing.
    moves(&mut test, second + point(px(2.), px(0.)), true);
    assert!(passes(&mut test, REST));
    // On to another item, and off the list.
    moves(&mut test, first, true);
    assert!(!passes(&mut test, Duration::from_millis(1)));
    assert!(passes(&mut test, REST));
    moves(&mut test, point(px(-5.), px(-5.)), true);
    assert!(!passes(&mut test, REST));
}

#[gpui::test]
fn the_card_goes_with_a_touch_and_when_the_pen_is_gone(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "b.txt"]), cx);
    let first = at(&mut test, 0);
    moves(&mut test, first, true);
    assert!(passes(&mut test, REST));
    test.cx.simulate_mouse_down(first, MouseButton::Right, Modifiers::default());
    assert!(!passes(&mut test, REST));
    // The button of a pen comes as the right one, which opens the menu.
    test.cx.simulate_mouse_up(first, MouseButton::Right, Modifiers::default());
    assert!(test.asked.borrow().iter().any(|command| matches!(command, crate::app::Command::ShowMenu(_))));

    moves(&mut test, first, true);
    assert!(passes(&mut test, REST));
    assert!(!passes(&mut test, GONE));
}
