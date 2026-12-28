//! The folders above the open one, in columns.

use std::fs;

use backend_core::{actions::ActionId, navigation::Visit};
use gpui::TestAppContext;

use super::tests::{Test, TestFolder, named};
use super::*;

/// `one/two/three` with a file beside each.
fn made() -> TestFolder {
    let folder = TestFolder::new(&["a.txt"]);
    fs::create_dir_all(folder.0.join("one/two/three")).unwrap();
    for file in ["one/b.txt", "one/two/c.txt"] {
        fs::write(folder.0.join(file), "").unwrap();
    }
    folder
}

fn columns<'a>(folder: &TestFolder, inner: &str, cx: &'a mut TestAppContext) -> Test<'a> {
    let mut test = Test::at(Place::Folder(folder.0.join(inner)), cx);
    test.until("the folder is here", |view| view.state == State::Ready);
    test.act(ActionId::ViewColumns);
    test.until("the columns are here", |view| view.shown_parents().iter().all(|(_, rows)| *rows > 0));
    test
}

#[gpui::test]
fn the_folders_above_are_columns_and_the_open_one_is_the_last(cx: &mut TestAppContext) {
    let folder = made();
    let mut test = columns(&folder, "one/two", cx);
    // 800 wide: two columns and the open folder.
    let shown = test.view.read_with(test.cx, |view, _| view.shown_parents());
    assert_eq!(shown, [(folder.0.clone(), 2), (folder.0.join("one"), 2)]);
    let width = test.view.read_with(test.cx, |view, _| view.width);
    assert!((300. ..=360.).contains(&width), "{width}");
    // Another view has none, and neither has one of two folders side by side.
    test.act(ActionId::ViewDetails);
    assert!(test.view.read_with(test.cx, |view, _| view.shown_parents().is_empty()));
    test.act(ActionId::ViewColumns);
    test.view.update(test.cx, |view, cx| view.set_split(true, cx));
    assert!(test.view.read_with(test.cx, |view, _| view.shown_parents().is_empty()));
}

#[gpui::test]
fn right_goes_in_left_goes_back_and_the_columns_stay(cx: &mut TestAppContext) {
    let folder = made();
    let mut test = columns(&folder, "one/two", cx);
    test.cx.simulate_keystrokes("home right");
    let three = folder.0.join("one/two/three");
    let went =
        |command: &Command, to: &std::path::Path| matches!(command, Command::Go(Place::Folder(place)) if place == to);
    assert!(went(test.asked.borrow().last().unwrap(), &three));
    test.cx.simulate_keystrokes("left");
    let back = |command: &Command| matches!(command, Command::Reveal(place) if *place == folder.0.join("one/two"));
    assert!(back(test.asked.borrow().last().unwrap()));
    // On a file, right has nothing to go into.
    let count = test.asked.borrow().len();
    test.cx.simulate_keystrokes("end right");
    assert_eq!(test.asked.borrow().len(), count);
    // The next folder remembers no columns, but going on does not end them.
    let visit = Visit { place: Place::Folder(three), scroll: 0., selection: SavedSelection::default() };
    test.view.update_in(test.cx, |view, window, cx| view.open(&visit, window, cx));
    test.until("the next folder", |view| view.state == State::Ready && view.shown_parents().len() == 2);
    let last = test.view.read_with(test.cx, |view, _| (view.view_as, view.shown_parents().pop().unwrap().0));
    assert_eq!(last, (ViewAs::Columns, folder.0.join("one/two")));
}

#[gpui::test]
fn a_column_follows_its_folder(cx: &mut TestAppContext) {
    let folder = made();
    let mut test = columns(&folder, "one/two", cx);
    fs::write(folder.0.join("one/new.txt"), "").unwrap();
    test.until("the new file", |view| view.shown_parents()[1].1 == 3);
    test.act(ActionId::ShowHidden);
    test.until("all are read again", |view| view.shown_parents().iter().all(|(_, rows)| *rows > 0));
}

#[gpui::test]
fn a_drive_has_no_columns(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt"]), cx);
    test.view.update(test.cx, |view, _| view.place = Place::Folder(r"C:\".into()));
    test.act(ActionId::ViewColumns);
    assert!(test.view.read_with(test.cx, |view, _| view.shown_parents().is_empty()));
    test.cx.simulate_keystrokes("left");
    assert!(test.asked.borrow().is_empty());
}
