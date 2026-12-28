use std::{fs, path::Path};

use backend_core::{items::Item, navigation::Place};
use gpui::TestAppContext;

use super::*;
use crate::files::{
    State,
    draw::pictures::key_in,
    tests::{Test, TestFolder, item, named},
};

const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn turn_on(test: &mut Test) {
    test.view.update(test.cx, |view, cx| {
        view.show_column(&ColumnId::Checksum, true, cx);
    });
}

fn sum_of(view: &FolderView, name: &str) -> Option<Result<SharedString, ()>> {
    let item = view.rows.items.iter().position(|item| item.name == name)?;
    view.sums.of(&view.rows, item).cloned()
}

#[gpui::test]
fn every_file_gets_its_checksum(cx: &mut TestAppContext) {
    let names: Vec<String> = (100..300).map(|number| format!("{number}.txt")).collect();
    let folder = TestFolder::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
    for name in &names {
        fs::write(folder.0.join(name), "abc").unwrap();
    }
    let mut test = Test::at(Place::Folder(folder.0.clone()), cx);
    test.until("rows", |view| view.state == State::Ready && view.rows.items.len() == 200);
    assert!(test.view.read_with(test.cx, |view, _| view.sums.known.is_empty()), "nothing is read while it is off");
    turn_on(&mut test);
    test.until("those on screen are asked for", |view| !view.sums.first.is_empty());
    let key = |name| key_in(Path::new(""), name);
    test.view.read_with(test.cx, |view, _| {
        assert!(view.sums.first.contains(&key("100.txt")) && !view.sums.first.contains(&key("299.txt")));
    });
    test.cx.executor().advance_clock(WAIT);
    test.until("all of them", |view| view.sums.known.len() == 200);
    let sum = test.view.read_with(test.cx, |view, _| sum_of(view, "299.txt"));
    assert_eq!(sum, Some(Ok(ABC.into())));
    fs::write(folder.0.join("150.txt"), "changed").unwrap();
    test.until("the change is seen", |view| sum_of(view, "150.txt").is_none());
    test.cx.executor().advance_clock(WAIT);
    test.until("the changed one again", |view| {
        sum_of(view, "150.txt").is_some_and(|sum| sum.is_ok_and(|sum| sum != ABC))
    });
}

#[gpui::test]
fn what_is_only_online_is_never_read(cx: &mut TestAppContext) {
    let online = Item { cloud_only: true, ..item("online.txt") };
    let mut rows = named(&["folder"]);
    let folder = Item { kind: ItemKind::Folder, ..item("folder") };
    rows.items = std::sync::Arc::new(vec![folder, online]);
    rows.visible = vec![0, 1];
    let mut test = Test::with(rows, cx);
    turn_on(&mut test);
    test.cx.run_until_parked();
    test.view.read_with(test.cx, |view, _| {
        assert!(view.column_width(&ColumnId::Checksum).is_some());
        assert!(view.sums.is_asked && view.sums.reader.is_none() && view.sums.known.is_empty());
    });
}
