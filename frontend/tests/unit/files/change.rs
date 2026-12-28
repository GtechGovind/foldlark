//! What happens when the folder changes, or the pane closes, in the middle of something.

use std::time::Duration;

use backend_core::actions::ActionId;
use backend_engine::files::{FolderEvent, InBin};
use gpui::{
    AppContext, ExternalPaths, FileDropEvent, Modifiers, MouseButton, MouseDownEvent, ScrollDelta, ScrollEvent,
    TestAppContext, point, size,
};

use super::tests::{Test, item, many, named, rows};
use super::*;
use backend_core::settings::ColumnId;

/// The rows after everything that was there is gone and `names` came.
fn instead(old: usize, names: &[&str]) -> FolderEvent {
    FolderEvent::Rows(Rows { places: Some(vec![None; old]), ..named(names) })
}

#[gpui::test]
fn a_folder_that_vanishes_under_held_files_is_no_target(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["one", "two", "z.txt"]), cx);
    let position = test.at_row(1);
    let paths = ExternalPaths([ItemPath::from(r"C:\other\x.txt")].into_iter().collect());
    test.cx.simulate_event(FileDropEvent::Entered { position, paths });
    test.cx.simulate_event(FileDropEvent::Pending { position });
    test.send(instead(3, &["a.txt"]));
    assert!(
        test.view.read_with(test.cx, |view, _| view.pointer.over.as_ref().is_none_or(|over| over.folder.is_none()))
    );
}

#[gpui::test]
fn the_name_of_a_new_folder_is_not_lost_with_an_old_one(cx: &mut TestAppContext) {
    // The list still shows a folder of that name which was moved away a moment ago.
    let mut test = Test::with(named(&["New folder", "z.txt"]), cx);
    test.view.update(test.cx, |view, cx| view.select_name("New folder".into(), true, cx));
    test.cx.run_until_parked();
    test.cx.simulate_input("mine");
    test.send(FolderEvent::Rows(Rows { places: Some(vec![None, Some(0)]), ..named(&["z.txt", "New folder"]) }));
    let facts = |test: &mut Test| test.view.read_with(test.cx, |view, cx| view.rename_facts(cx));
    assert_eq!(facts(&mut test).unwrap().0, "mine");
    test.send(instead(2, &["z.txt"]));
    assert!(facts(&mut test).is_none());
}

#[gpui::test]
fn letting_go_after_a_change_never_selects_another_file(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["b.txt", "c.txt"]), cx);
    test.act(ActionId::SelectAll);
    let at = test.at_row(0);
    test.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    // "a.txt" comes in where "b.txt" was.
    test.send(FolderEvent::Rows(Rows { places: Some(vec![Some(0), Some(1)]), ..named(&["b.txt", "c.txt", "a.txt"]) }));
    test.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    assert_eq!(test.selected(), ["b.txt", "c.txt"]);
}

#[gpui::test]
fn a_double_click_opens_only_what_was_clicked_first(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["b.txt"]), cx);
    test.click(0, Modifiers::default());
    test.send(FolderEvent::Rows(Rows { places: Some(vec![Some(0)]), ..named(&["b.txt", "a.txt"]) }));
    let position = test.at_row(0);
    test.cx.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    assert!(test.asked.borrow().is_empty());
    assert_eq!(test.selected(), ["a.txt"]);
}

#[gpui::test]
fn a_pane_that_closes_during_a_drag_forgets_the_drag(cx: &mut TestAppContext) {
    let test = Test::with(named(&["a.txt"]), cx);
    let run: Run = std::rc::Rc::new(|_, _, _| {});
    let other = test.cx.update(|window, cx| cx.new(|cx| FolderView::new(Place::Home, run, window, cx)));
    other.update_in(test.cx, |view, window, cx| {
        view.place = Place::Folder(r"C:\made up".into());
        view.folder_event(FolderEvent::Rows(named(&["a.txt"])), window, cx);
        view.action(ActionId::SelectAll, window, cx);
        view.drag_out(window, cx);
    });
    drop(other);
    test.cx.run_until_parked();
    assert!(!test.cx.update(|_, cx| input::drag::is_own_drag(cx)));
}

#[gpui::test]
fn a_right_drag_let_go_outside_the_window_ends(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["sub", "a.txt"]), cx);
    let (from, to) = (test.at_row(1), test.at_row(0));
    test.cx.simulate_mouse_down(from, MouseButton::Right, Modifiers::default());
    test.cx.simulate_mouse_move(to, MouseButton::Right, Modifiers::default());
    test.cx.simulate_mouse_move(to, MouseButton::Right, Modifiers::default());
    assert!(test.view.read_with(test.cx, |view, _| view.pointer.over.is_some()));
    test.cx.simulate_mouse_move(from, None, Modifiers::default());
    assert!(test.view.read_with(test.cx, |view, _| view.pointer.over.is_none()));
    assert!(!test.cx.update(|_, cx| cx.has_global::<input::inner_drag::InnerDrag>()));
}

#[gpui::test]
fn a_new_look_that_never_came_does_not_scroll_later(cx: &mut TestAppContext) {
    let mut test = Test::with(many(1000), cx);
    test.act(ActionId::SortByDate);
    let visit = Visit { place: Place::Home, scroll: 0., selection: SavedSelection::default() };
    test.view.update_in(test.cx, |view, window, cx| view.open(&visit, window, cx));
    test.send(FolderEvent::Rows(many(1000)));
    test.view.update(test.cx, |view, _| view.scroll_to(720.));
    let places = Some((0..1000).map(Some).collect());
    test.send(FolderEvent::Rows(Rows { places, ..many(1000) }));
    assert_eq!(test.view.read_with(test.cx, |view, _| view.scrolled()), 720.);
}

#[gpui::test]
fn leaving_before_the_rows_came_keeps_the_place_to_go_back_to(cx: &mut TestAppContext) {
    let test = Test::with(Rows::default(), cx);
    let selection = SavedSelection { names: vec!["40.txt".into()], focused: None };
    let visit = Visit { place: Place::Home, scroll: 500., selection: selection.clone() };
    test.view.update_in(test.cx, |view, window, cx| view.open(&visit, window, cx));
    assert_eq!(test.view.read_with(test.cx, |view, _| view.position()), (500., selection));
}

#[gpui::test]
fn scrolling_while_a_folder_loads_is_not_undone(cx: &mut TestAppContext) {
    let mut test = Test::with(Rows::default(), cx);
    test.view.update(test.cx, |view, _| view.restore = Some((720., SavedSelection::default())));
    test.send(FolderEvent::Rows(Rows { is_loading: true, ..many(1000) }));
    test.cx.simulate_event(ScrollEvent {
        position: point(px(300.), px(300.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-360.))),
        ..ScrollEvent::default()
    });
    let scrolled = test.view.read_with(test.cx, |view, _| view.scrolled());
    assert!(scrolled > 720., "{scrolled}");
    test.send(FolderEvent::Rows(many(1000)));
    assert_eq!(test.view.read_with(test.cx, |view, _| view.scrolled()), scrolled);
}

#[gpui::test]
fn the_keyboard_returns_to_the_list_when_the_folder_goes_during_a_rename(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt"]), cx);
    test.click(0, Modifiers::default());
    test.act(ActionId::Rename);
    test.send(FolderEvent::Failed { code: "not_found", above: None });
    assert!(test.view.update_in(test.cx, |view, window, _| view.focus.is_focused(window)));
}

#[gpui::test]
fn files_cannot_be_dropped_on_a_folder_that_is_gone(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt"]), cx);
    test.send(FolderEvent::Failed { code: "not_found", above: None });
    assert!(test.view.read_with(test.cx, |view, _| view.target(None)).is_none());
}

#[gpui::test]
fn deleted_photos_with_one_name_keep_their_own_picture(cx: &mut TestAppContext) {
    let mut test = Test::with(Rows::default(), cx);
    test.view.update(test.cx, |view, _| view.place = Place::RecycleBin);
    let bin = |path: &str| InBin { path: path.into(), original: r"C:\one\a.jpg".into() };
    let new = Rows { bin: vec![bin("first"), bin("second")].into(), ..rows(vec![item("a.jpg"), item("a.jpg")]) };
    test.send(FolderEvent::Rows(new));
    test.act(ActionId::ViewIcons);
    test.cx.executor().advance_clock(Duration::from_millis(100));
    test.until("both pictures", |view| view.loaded_pictures() == ["first", "second"]);
}

#[gpui::test]
fn a_narrow_pane_still_shows_names(cx: &mut TestAppContext) {
    let test = Test::with(named(&["a.txt"]), cx);
    for width in [260., 420., 800.] {
        test.cx.simulate_resize(size(px(width), px(400.)));
        test.cx.run_until_parked();
        let name = test.view.read_with(test.cx, |view, _| view.name_width());
        assert!(name >= 140., "{name} of {width}");
    }
    // Nor can another column push them out.
    test.view.update(test.cx, |view, cx| view.set_column(&ColumnId::Date, 480., cx));
    assert!(test.view.read_with(test.cx, |view, _| view.name_width()) >= 140.);
    assert!(test.view.read_with(test.cx, |view, _| view.column_width(&ColumnId::Type).is_some()));
}

#[gpui::test]
fn what_is_wrong_with_a_name_never_covers_it(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..100).map(|at| format!("{at:03}.txt")).collect();
    let mut test = Test::with(named(&names.iter().map(String::as_str).collect::<Vec<_>>()), cx);
    // The first one has room below it, the last one stands at the end of the window.
    for key in ["home", "end"] {
        test.cx.simulate_keystrokes(key);
        test.act(ActionId::Rename);
        test.cx.simulate_input("a?");
        test.cx.run_until_parked();
        let name = test.cx.debug_bounds("rename").unwrap();
        let problem = test.cx.debug_bounds("name-problem").unwrap();
        assert!(!problem.intersects(&name), "{key}: {problem:?} {name:?}");
        test.cx.simulate_keystrokes("escape");
    }
}
