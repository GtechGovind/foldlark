//! With a real PowerShell, but never with its history: that file belongs to the user of this PC.

use backend_core::navigation::Place;
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, size};

use super::*;
use crate::{
    app::portable::install,
    window::tests::{Folder, go, messages, spoken, start, until},
};

/// A window at the folder "one", with a terminal that waits for a command.
fn open(cx: &mut TestAppContext) -> (Folder, Entity<MainWindow>, &mut VisualTestContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    // An app that runs from a folder keeps no history.
    cx.cx.update(|cx| install(false, cx));
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.simulate_keystrokes("ctrl-j");
    until(cx, |cx| text(&view, cx).contains("one>"));
    (folder, view, cx)
}

fn text(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> String {
    cx.run_until_parked();
    view.read_with(cx, |view, cx| {
        let Some((terminal, _)) = &view.terminal.view else { return String::new() };
        terminal.read(cx).terminal.look(|screen| {
            let count = screen.history() + screen.size().1;
            // The end of a long line stands at the start of the next one.
            (0..count).map(|at| screen.text(at, 0..usize::MAX)).collect()
        })
    })
}

fn is_shown(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> (bool, bool) {
    view.update_in(cx, |view, window, cx| (view.terminal.is_shown, view.is_in_terminal(window, cx)))
}

#[gpui::test]
fn the_terminal_goes_along_and_keeps_its_keys(cx: &mut TestAppContext) {
    let (folder, view, cx) = open(cx);
    assert_eq!(is_shown(&view, cx), (true, true));
    assert!(spoken(cx).iter().any(|node| node["role"] == "Terminal" && node["label"] == "Terminal"));
    // It has as many places as there is room for.
    let (columns, rows) = view.read_with(cx, |view, cx| {
        let grid = view.terminal.view.as_ref().unwrap().0.read(cx).grid;
        (grid.columns, grid.rows)
    });
    assert!(columns > 80 && (6..30).contains(&rows), "{columns} {rows}");

    // Keys that mean something to the files belong to the terminal now.
    cx.simulate_input("Write-Output \"$(40 + 2)!\"");
    cx.simulate_keystrokes("enter");
    until(cx, |cx| text(&view, cx).contains("42!"));
    go(&view, &folder.make("it's two"), cx);
    until(cx, |cx| text(&view, cx).contains("it's two>"));

    // The way to the folder took the keyboard to the files. The key brings it back first.
    assert_eq!(is_shown(&view, cx), (true, false));
    cx.simulate_keystrokes("ctrl-j");
    assert_eq!(is_shown(&view, cx), (true, true));
    // The same key hides it, and it goes on behind. The files have the keyboard again.
    cx.simulate_keystrokes("ctrl-j");
    assert_eq!(is_shown(&view, cx), (false, false));
    cx.simulate_keystrokes("ctrl-j");
    assert_eq!(is_shown(&view, cx), (true, true));
    assert!(text(&view, cx).contains("42!"));

    cx.simulate_input("exit");
    cx.simulate_keystrokes("enter");
    until(cx, |cx| is_shown(&view, cx) == (false, false));
    assert!(view.read_with(cx, |view, _| view.terminal.view.is_none()));
    assert_eq!(messages(cx), 0);
}

#[gpui::test]
fn text_is_selected_with_the_mouse(cx: &mut TestAppContext) {
    let (_folder, view, cx) = open(cx);
    cx.simulate_input("Write-Output \"$('ab' + 'cd') $(1 + 1)\"");
    cx.simulate_keystrokes("enter");
    until(cx, |cx| text(&view, cx).contains("abcd 2"));
    cx.run_until_parked();
    let terminal = view.read_with(cx, |view, _| view.terminal.view.as_ref().unwrap().0.clone());
    let (row, grid) = terminal.read_with(cx, |terminal, _| {
        let is_it = |screen: &terminal::Screen, row: &usize| screen.text(*row, 0..usize::MAX) == "abcd 2";
        let row = terminal.terminal.look(|screen| (0..500).find(|row| is_it(screen, row)).unwrap());
        (row, terminal.grid)
    });
    let at = |column: f32| {
        let row = (row - grid.first) as f32 + 0.5;
        grid.bounds.origin + point(grid.cell.width * column, grid.cell.height * row)
    };
    cx.simulate_mouse_down(at(1.), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(6.), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at(6.), MouseButton::Left, Modifiers::none());
    let selected = |cx: &mut VisualTestContext| terminal.read_with(cx, |terminal, _| terminal.selected_text());
    assert_eq!(selected(cx).as_deref(), Some("bcd 2"));
    // A second click selects the word.
    let twice =
        gpui::MouseDownEvent { button: MouseButton::Left, position: at(2.), click_count: 2, ..Default::default() };
    cx.simulate_event(twice);
    assert_eq!(selected(cx).as_deref(), Some("abcd"));
    // Typing goes to the end, and nothing stays selected.
    cx.simulate_input("x");
    assert_eq!(selected(cx), None);
}
