use super::*;

fn picture(width: u32, height: u32, base64: &str) -> bool {
    checked(Shown::Picture { width, height, base64: base64.into() }).is_some()
}

#[test]
fn a_picture_has_the_size_it_says() {
    assert!(picture(1, 1, "AAAAAA=="));
    assert!(!picture(2, 1, "AAAAAA=="));
    assert!(!picture(0, 0, ""));
    assert!(!picture(u32::MAX, u32::MAX, "AAAAAA=="));
    assert!(!picture(1, 1, "no base64!"));
}

#[test]
fn a_table_is_cut_and_never_empty() {
    assert!(checked(Shown::Table(Vec::new())).is_none());
    assert!(checked(Shown::Table(vec![Vec::new()])).is_none());
    let rows = vec![vec!["a\u{202e}\u{0}b".to_owned(); MOST_CELLS + 1], vec!["c".into()]];
    let Some(Checked::Table(table)) = checked(Shown::Table(rows)) else { panic!("no table") };
    assert!(table.is_cut);
    assert_eq!((table.columns, table.rows.len(), table.rows[0][0].as_str()), (MOST_CELLS, 2, "ab"));
}

#[test]
fn texts_lose_what_nobody_sees() {
    assert_eq!(clean("  a\u{200b}\r\nb\u{2066} ", 100, true), "a\nb");
    assert_eq!(clean("a\nb", 100, false), "ab");
    assert_eq!(clean("ääää", 2, false), "ää");
}
