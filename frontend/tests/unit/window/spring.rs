use backend_core::{actions::ActionId, navigation::Place};
use gpui::{
    ExternalPaths, FileDropEvent, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px,
};

use super::*;
use crate::{
    app::Command,
    window::tests::{go, place, run, start, until},
};

fn hold(at: Point<Pixels>, cx: &mut VisualTestContext) {
    let paths = ExternalPaths([r"C:\no-such-7f3a\a".into()].into_iter().collect());
    cx.simulate_event(FileDropEvent::Entered { position: at, paths });
    cx.simulate_event(FileDropEvent::Pending { position: at });
    cx.executor().advance_clock(HOLD);
    cx.run_until_parked();
}

fn middle(name: &'static str, cx: &mut VisualTestContext) -> Point<Pixels> {
    cx.debug_bounds(name).unwrap().center()
}

/// Looks for the first folder row from top to bottom, as a hand would.
fn first_row(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> Point<Pixels> {
    folder_and_below(view, cx).0
}

/// The first folder row, and the name in the row below it.
pub fn folder_and_below(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> (Point<Pixels>, Point<Pixels>) {
    until(cx, |cx| view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).shown > 0));
    let front = cx.debug_bounds("front").unwrap();
    let paths = ExternalPaths([r"C:\no-such-7f3a\a".into()].into_iter().collect());
    cx.simulate_event(FileDropEvent::Entered { position: front.origin, paths });
    let steps = (0..60).map(|step| point(front.center().x, front.top() + px(step as f32 * 10.)));
    let mut is_folder = |at: &Point<Pixels>| {
        cx.simulate_event(FileDropEvent::Pending { position: *at });
        view.read_with(cx, |view, cx| view.held_folder(cx).is_some())
    };
    let is_folder: Vec<_> = steps.map(|at| (at, is_folder(&at))).skip_while(|(_, is_folder)| !is_folder).collect();
    cx.simulate_event(FileDropEvent::Exited);
    let below = is_folder.iter().find(|(_, is_folder)| !is_folder).expect("nothing below").0;
    (is_folder.first().expect("no folder row").0, point(front.left() + px(90.), below.y + px(8.)))
}

#[gpui::test]
fn holding_files_over_a_folder_opens_it_and_leaving_goes_back(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (outer, inner) = (folder.make("outer"), folder.make(r"outer\inner"));
    folder.make(r"outer\inner\deepest");
    go(&view, &outer, cx);
    let row = first_row(&view, cx);
    hold(row, cx);
    assert_eq!(place(&view, cx), Place::Folder(inner.clone()));
    // What is below the pointer now does not open by itself. Only a move means the user wants it.
    until(cx, |cx| view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).shown > 0));
    hold(row, cx);
    assert_eq!(place(&view, cx), Place::Folder(inner));
    cx.simulate_event(FileDropEvent::Exited);
    assert_eq!(place(&view, cx), Place::Folder(outer));
    // Nothing is left of the visit, not even in the history.
    assert!(!view.read_with(cx, |view, _| view.active_panes().unwrap().active().can_go_forward()));
}

#[gpui::test]
fn holding_files_over_a_tab_or_a_part_of_the_path_opens_it(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (above, inside) = (folder.make("above"), folder.make(r"above\inside"));
    run(&view, Command::Action(ActionId::NewTab), cx);
    go(&view, &inside, cx);
    until(cx, |cx| cx.debug_bounds("sheet-0").is_some());
    let last = view.read_with(cx, |view, _| view.lines_behind(false).last().unwrap().len() - 1);
    let sheet = view.read_with(cx, |view, _| view.lines_behind(false).len() - 1);
    let part: &'static str = format!("part-{sheet}-{last}").leak();
    hold(middle(part, cx), cx);
    assert_eq!(place(&view, cx), Place::Folder(above.clone()));
    let tab = middle("tab-0", cx);
    hold(tab, cx);
    assert_eq!(place(&view, cx), Place::Home);
    cx.simulate_event(FileDropEvent::Exited);
    assert_eq!(place(&view, cx), Place::Folder(inside.clone()));

    // Dropped files are where the user wanted them, so the window stays there.
    hold(middle(part, cx), cx);
    let position = middle("name", cx);
    cx.simulate_event(FileDropEvent::Submit { position });
    cx.simulate_event(FileDropEvent::Exited);
    assert_eq!(place(&view, cx), Place::Folder(above));
}

#[gpui::test]
fn passing_over_something_opens_nothing(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::RecycleBin);
    run(&view, Command::Action(ActionId::NewTab), cx);
    let (tab, name) = (middle("tab-0", cx), middle("tab-1", cx));
    let paths = ExternalPaths([r"C:\no-such-7f3a\a".into()].into_iter().collect());
    cx.simulate_event(FileDropEvent::Entered { position: tab, paths });
    cx.executor().advance_clock(HOLD / 2);
    cx.simulate_event(FileDropEvent::Pending { position: name });
    cx.executor().advance_clock(HOLD);
    cx.run_until_parked();
    assert_eq!(place(&view, cx), Place::Home);
}

/// Moves files that Windows does not know of, with this button.
pub fn drag_ours(button: MouseButton, from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(from, button, Modifiers::default());
    // The first move starts the drag.
    for at in [from + point(px(12.), px(0.)), to, to] {
        cx.simulate_mouse_move(at, button, Modifiers::default());
        cx.run_until_parked();
    }
}

#[gpui::test]
fn files_dragged_with_the_right_button_open_folders_too(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (outer, inner) = (folder.make("outer"), folder.make(r"outer\inner"));
    std::fs::write(outer.join("a.txt"), "a").unwrap();
    go(&view, &outer, cx);
    let (row, file) = folder_and_below(&view, cx);
    drag_ours(MouseButton::Right, file, row, cx);
    assert!(cx.debug_bounds("shelf").is_some(), "the shelf takes them too");
    cx.executor().advance_clock(HOLD);
    cx.run_until_parked();
    assert_eq!(place(&view, cx), Place::Folder(inner.clone()));
    cx.simulate_mouse_up(row, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(place(&view, cx), Place::Folder(inner));
    assert!(!view.read_with(cx, |view, _| view.spring.has_files));
}
