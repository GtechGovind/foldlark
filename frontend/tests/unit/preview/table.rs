use super::*;

#[test]
fn columns_have_room_for_their_text() {
    let long = "x".repeat(500);
    let table = Table::read(&format!("a,name of something,c\n1,2,{long}\n4\n"));
    let rows = Rows::new(table);
    assert_eq!(rows.widths[0], NARROWEST);
    assert!(rows.widths[1] > rows.widths[0]);
    assert_eq!(rows.widths[2], WIDEST);
    // The first column counts, and a short row has empty cells.
    assert_eq!([rows.cell(0, 0), rows.cell(0, 1), rows.cell(1, 1), rows.cell(1, 3)], ["1", "1", "4", ""]);
}

#[gpui::test]
fn tables_and_json_show_their_form_and_are_copied(cx: &mut gpui::TestAppContext) {
    use crate::preview::{
        content::Content,
        tests::{TestFolder, open_window, show, wait},
    };
    let folder = TestFolder::new();
    let (preview, _, cx) = open_window(&folder, cx);
    show(&preview, &folder.file("a.csv", "name;count\nfirst;1\n\"two\nlines\";2\n"), cx);
    wait(&preview, cx, |preview, cx| {
        let Content::Table(view) = &preview.shown.as_ref().unwrap().content else { return false };
        view.read(cx).facts(cx) == ["2 rows", "2 columns"]
            && view.read(cx).all(cx) == "name\tcount\nfirst\t1\ntwo lines\t2"
    });
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    // From now on the table has the keyboard.
    cx.simulate_keystrokes("right down ctrl-c");
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("2"));
    // Closing works from there too.
    cx.simulate_keystrokes("space");
    if preview.read_with(cx, |preview, _| preview.is_open()) {
        cx.simulate_keystrokes("escape escape");
    }
    assert!(!preview.read_with(cx, |preview, _| preview.is_open()));

    show(&preview, &folder.file("a.json", r#"{"a": [1, "x"]}"#), cx);
    wait(&preview, cx, |preview, _| matches!(preview.shown.as_ref().unwrap().content, Content::Tree(_)));
    cx.simulate_keystrokes("end ctrl-c");
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("x"));
}
