use super::super::samples::*;
use super::*;
use std::{fs::File, io::Write, time::Instant};

fn rows(text: &OpenText, position: u64, known: (u64, u64)) -> Rows {
    text.rows(&RowsWanted { position, columns: 80, known }, &Cancel::default()).unwrap()
}

fn open(folder: &TestFolder, bytes: &[u8]) -> OpenText {
    OpenText::open(&folder.file("a.txt", bytes)).unwrap().unwrap()
}

#[test]
fn numbers_are_right_from_any_known_line_in_every_encoding() {
    let folder = TestFolder::new();
    let text: String = (1..=20_000).map(|number| format!("line {number} é\r\n")).collect();
    let utf16 = |bytes: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(bytes).collect::<Vec<_>>();
    let latin = text.chars().map(|letter| letter as u8).collect();
    let marked = [&[0xEF, 0xBB, 0xBF], text.as_bytes()].concat();
    let marked16 = [&[0xFF, 0xFE][..], &utf16(u16::to_le_bytes)].concat();
    let all = [text.clone().into_bytes(), marked, marked16, utf16(u16::to_le_bytes), utf16(u16::to_be_bytes), latin];
    for bytes in all {
        let text = open(&folder, &bytes);
        let check = |rows: &Rows| {
            for row in &rows.rows {
                assert_eq!(*row.text, format!("line {} é", row.number.unwrap()));
            }
        };
        let first = rows(&text, 0, (0, 1));
        check(&first);
        assert!(first.from_start && !first.to_end && first.rows[0].number == Some(1));

        let middle = rows(&text, text.size() / 2, (0, 1));
        check(&middle);
        assert!(!middle.from_start && !middle.to_end);
        // Going back from a known line, and forward again.
        let known = (middle.rows[0].position, middle.rows[0].number.unwrap());
        check(&rows(&text, text.size() / 3, known));
        let last = rows(&text, text.size(), known);
        check(&last);
        assert!(last.to_end && last.rows.last().unwrap().number == Some(20_000));
    }
}

#[test]
fn long_lines_continue_on_rows_without_a_number() {
    let folder = TestFolder::new();
    let long = "x".repeat(20_000);
    let text = open(&folder, format!("a\tb\n{long}\n日本語\u{0}\n\nend").as_bytes());
    let rows = rows(&text, 0, (0, 1));
    let numbered: Vec<_> = rows.rows.iter().filter_map(|row| Some((row.number?, &*row.text))).collect();
    assert_eq!(numbered, [(1, "a   b"), (2, &long[..80]), (3, "日本語 "), (4, ""), (5, "end")]);
    let pieces: String = rows.rows.iter().map(|row| &*row.text).filter(|text| text.starts_with('x')).collect();
    assert_eq!(pieces, long);
    assert!(rows.rows.iter().all(|row| row.text.chars().count() <= 80));

    let mut wide = Vec::new();
    for_each_row("日本語ab", 4, |row| wide.push(row.to_owned()));
    assert_eq!(wide, ["日本", "語ab"]);
}

#[test]
fn empty_and_tiny_files() {
    let folder = TestFolder::new();
    for (bytes, count) in [(&b""[..], 0), (b"\xEF\xBB\xBF", 0), (b"a", 1), (b"\n", 1), (b"a\n\nb", 3)] {
        let rows = rows(&open(&folder, bytes), 0, (0, 1));
        assert!(rows.from_start && rows.to_end);
        assert_eq!(rows.rows.len(), count);
    }
}

#[test]
fn a_file_that_was_cut_is_an_error_and_not_an_empty_text() {
    let folder = TestFolder::new();
    let text = open(&folder, &b"a line\n".repeat(1000));
    folder.file("a.txt", b"new\n");
    let wanted = RowsWanted { position: 6000, columns: 80, known: (0, 1) };
    assert_eq!(text.rows(&wanted, &Cancel::default()).unwrap_err(), MediaError::ReadFailed);
}

#[test]
fn a_two_gigabyte_file_opens_and_jumps_at_once() {
    let folder = TestFolder::new();
    let path = folder.path("big.log");
    let mut file = File::create(&path).unwrap();
    file.write_all(&b"one line of a log\n".repeat(10_000)).unwrap();
    // The rest is zeros that Windows does not write, so the test stays quick.
    file.set_len(2 << 30).unwrap();
    drop(file);
    let start = Instant::now();
    let text = OpenText::open(&path).unwrap().unwrap();
    assert_eq!(rows(&text, 0, (0, 1)).rows[2].number, Some(3));
    let far = rows(&text, 1 << 30, (0, 1));
    assert!(!far.rows.is_empty() && far.rows.iter().all(|row| row.number.is_none()));
    assert!(rows(&text, 2 << 30, (0, 1)).to_end);
    let took = start.elapsed();
    eprintln!("three places of 2 GB: {took:?}");
    // An unoptimised build on a busy PC needs up to two seconds, and reading all of the file far more than five.
    assert!(took.as_secs() < 5);
}
