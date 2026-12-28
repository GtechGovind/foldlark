use backend_core::{items::Item, navigation::Place};
use gpui::TestAppContext;

use super::*;
use crate::files::{
    State,
    tests::{Test, TestFolder, item, named},
};

const CREATED: &str = "System.DateCreated";

fn show(test: &mut Test) {
    test.view.update(test.cx, |view, cx| view.show_column(&ColumnId::Property(CREATED.into()), true, cx));
    test.cx.run_until_parked();
}

#[gpui::test]
fn only_the_rows_on_screen_are_read(cx: &mut TestAppContext) {
    let names: Vec<String> = (100..400).map(|number| format!("{number}.txt")).collect();
    let folder = TestFolder::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut test = Test::at(Place::Folder(folder.0.clone()), cx);
    test.until("rows", |view| view.state == State::Ready && view.rows.items.len() == 300);
    assert!(test.view.read_with(test.cx, |view, _| view.details.asked.is_empty()), "nobody chose such a column");
    show(&mut test);
    test.cx.executor().advance_clock(WAIT);
    test.until("the first row", |view| view.property(0, CREATED).is_some_and(|text| !text.is_empty()));
    test.view.read_with(test.cx, |view, _| {
        assert!(view.property(299, CREATED).is_none());
        assert!(view.details.asked.len() < 100, "{}", view.details.asked.len());
    });
    test.until("what Windows calls it", |view| view.details.names == [CREATED]);
}

#[gpui::test]
fn what_is_only_online_is_never_read(cx: &mut TestAppContext) {
    let mut rows = named(&["online.txt"]);
    rows.items = std::sync::Arc::new(vec![Item { cloud_only: true, ..item("online.txt") }]);
    let mut test = Test::with(rows, cx);
    show(&mut test);
    test.view.read_with(test.cx, |view, _| {
        assert!(view.column_width(&ColumnId::Property(CREATED.into())).is_some());
        assert!(view.details.asked.is_empty() && view.details.reader.is_none());
    });
}

#[gpui::test]
fn until_windows_answers_the_end_of_its_name_is_shown(cx: &mut TestAppContext) {
    cx.update(|cx| {
        assert_eq!(label("System.Music.Artist", cx), "Artist");
        let one = Property { name: "System.Music.Artist".into(), label: "Contributing artists".into() };
        cx.set_global(Names { all: [one].into(), reader: None });
        assert_eq!(label("System.Music.Artist", cx), "Contributing artists");
    });
}
