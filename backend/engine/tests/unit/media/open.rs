use super::{super::samples::*, *};

fn shown(folder: &TestFolder, name: &str, bytes: &[u8]) -> Preview {
    let path = folder.file(name, bytes);
    folder.engine().media.preview(path, 500, 80).unwrap().next_blocking().unwrap()
}

#[test]
fn written_files_tables_and_json_keep_their_form() {
    let folder = TestFolder::new();
    assert!(matches!(shown(&folder, "a.md", b"# Title"), Preview::Written(text) if text == "# Title"));
    assert!(matches!(shown(&folder, "a.CSV", b"a;b\n1;2\n"), Preview::Table(table) if table.columns == 2));
    assert!(matches!(shown(&folder, "a.json", b"{\"a\": [1]}"), Preview::Tree(lines) if lines.len() == 3));
    // UTF-16, as Excel writes it.
    let wide: Vec<u8> = "\u{FEFF}a\tb\n1\t2\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert!(matches!(shown(&folder, "b.tsv", &wide), Preview::Table(table) if table.rows[1] == ["1", "2"]));
}

#[test]
fn what_has_no_form_opens_as_text() {
    let folder = TestFolder::new();
    assert!(matches!(shown(&folder, "a.json", b"{\"a\": "), Preview::Text(..)));
    assert!(matches!(shown(&folder, "a.csv", b""), Preview::Text(..)));
    assert!(matches!(shown(&folder, "empty.md", b"\n"), Preview::Text(..)));
    let long = b"some words\n".repeat(110_000);
    assert!(matches!(shown(&folder, "long.md", &long), Preview::Text(..)));
    // The ending of a video, but a program.
    assert!(matches!(shown(&folder, "main.ts", b"const a = 1;\n"), Preview::Text(..)));
}

#[test]
fn a_long_table_is_cut_after_a_whole_row() {
    let folder = TestFolder::new();
    let row = format!("{},b\n", "x".repeat(1990));
    let Preview::Table(table) = shown(&folder, "a.csv", row.repeat(9_000).as_bytes()) else { panic!() };
    assert!(table.is_cut);
    assert!(table.rows.iter().all(|row| row.len() == 2));
}

/// Beside the test there is no such program, as in a damaged installation.
#[test]
fn without_the_program_there_is_a_message_and_icons_still_show() {
    let folder = TestFolder::new();
    assert!(matches!(shown(&folder, "a.pdf", b"%PDF"), Preview::Problem("viewer_missing")));
    // Windows opens it by what is in it.
    assert!(matches!(shown(&folder, "a.ico", &bmp(16, 16, [1, 2, 3])), Preview::Sharp(_)));
    let look = folder.engine().media.first_look(folder.path("a.pdf"), 100, 10).unwrap();
    assert!(matches!(look.next_blocking(), Some(Preview::Problem("viewer_missing"))));
}
