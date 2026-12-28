use gpui::TestAppContext;

use super::*;
use crate::files::tests::{Test, named};

fn install(test: &mut Test, endings: &[&str], columns: usize) {
    let columns: Vec<_> = (0..columns)
        .map(|at| serde_json::json!({"id": format!("c{at}"), "name": format!("Lines {at}"), "endings": endings}))
        .collect();
    let text = serde_json::json!({
        "interface": 1, "id": "test.lines", "name": "Line count", "version": "1", "program": "lines.exe",
        "wants": ["names"], "columns": columns,
    });
    let manifest = backend_core::settings::Manifest::read(text.to_string().as_bytes()).unwrap();
    test.view.update(test.cx, |view, cx| {
        Backend::engine(cx).settings.try_out(|settings| settings.add_extension(manifest));
        view.settings_changed(cx);
    });
    test.cx.run_until_parked();
}

fn position(view: &FolderView, name: &str) -> usize {
    view.rows.items.iter().position(|item| item.name == name).unwrap()
}

fn count(test: &mut Test) -> usize {
    test.view.read_with(test.cx, |view, _| view.added_count())
}

#[gpui::test]
fn a_column_is_there_only_for_its_files_and_with_enough_room(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "b.png"]), cx);
    assert_eq!(count(&mut test), 0);
    install(&mut test, &["md"], 1);
    assert_eq!(count(&mut test), 0);
    install(&mut test, &["txt"], 3);
    let room = test.view.read_with(test.cx, |view, _| view.name_width());
    let fits = count(&mut test);
    assert!(fits >= 1 && room >= NARROWEST_NAME);
    test.view.update(test.cx, |view, _| view.set_size((420., 600.)));
    assert_eq!(count(&mut test), 0);
    test.view.update(test.cx, |view, cx| view.set_split(true, cx));
    assert_eq!(count(&mut test), 0);
    test.view.update(test.cx, |view, cx| view.set_split(false, cx));
    assert_eq!(count(&mut test), fits);
    test.view.update(test.cx, |view, cx| {
        Backend::engine(cx).settings.try_out(|settings| settings.use_extension("test.lines", false));
        view.settings_changed(cx);
    });
    test.cx.run_until_parked();
    assert_eq!(count(&mut test), 0);
}

#[gpui::test]
fn an_add_on_that_fails_leaves_empty_cells_and_is_not_asked_again(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "b.png"]), cx);
    // Its program is not there.
    install(&mut test, &["txt"], 1);
    test.until("it is asked", |view| view.added.reader.is_some());
    test.cx.executor().advance_clock(WAIT);
    test.until("it has answered", |view| !view.added.cells[0].is_empty());
    test.view.read_with(test.cx, |view, _| {
        assert_eq!(view.added.cells[0].len(), 1, "the picture is not asked about");
        assert_eq!(view.added.cell(0, &view.rows, position(view, "a.txt")), Some(&None));
    });
    test.view.update(test.cx, |_, cx| cx.notify());
    test.cx.run_until_parked();
    assert!(test.view.read_with(test.cx, |view, _| view.added.reader.is_none()));
}
