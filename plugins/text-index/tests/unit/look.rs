use super::*;
use backend_core::search::Words;

fn wanted(typed: &str) -> Wanted {
    Wanted::new(Words::parse(typed).unwrap().inside().unwrap()).unwrap()
}

fn shown(typed: &str, text: &str) -> Option<(u32, String)> {
    wanted(typed).find(text.as_bytes()).map(|line| (line.number.unwrap(), line.text))
}

#[test]
fn every_word_must_be_there_and_the_line_with_all_of_them_is_shown() {
    let text = "first budget\r\nnothing\r\n  the 2024 Budget\r\nbudget";
    assert_eq!(shown("text:budget", text), Some((1, "first budget".into())));
    assert_eq!(shown("text:budget 2024", text), Some((3, "the 2024 Budget".into())));
    assert_eq!(shown("text:first 2024", text), Some((1, "first budget".into())), "on two lines");
    assert_eq!(shown("text:budget 2025", text), None);
    assert_eq!(shown("text:\"2024 budget\"", text), Some((3, "the 2024 Budget".into())));
    assert_eq!(shown("text:\"budget 2024\"", text), None);
    assert_eq!(shown("text:(a.b)", "xaxb (A.B)"), Some((1, "xaxb (A.B)".into())), "signs are only signs");
    assert_eq!(shown("text:GRÖSSE отчёт", "größe grösse ОТЧЁТ"), Some((1, "größe grösse ОТЧЁТ".into())));
}

#[test]
fn a_pattern_works_line_by_line() {
    assert_eq!(shown(r"pattern:^fn \w+\($", "x fn a(\r\nfn main(\r\n"), Some((2, "fn main(".into())));
    let bad = |pattern: &str| Wanted::new(&Inside::Pattern(pattern.into())).err();
    assert_eq!(bad("(open"), Some("bad_pattern"));
    assert_eq!(bad("(a{1000}){1000}"), Some("bad_pattern"), "one that needs too much memory");
}

#[test]
fn lines_are_counted_across_blocks() {
    let wanted = wanted("text:one two");
    let mut look = Look::new(&wanted);
    assert!(!look.feed(b"a\none\n"));
    assert!(!look.feed(b"b\ntwo\n"));
    assert!(look.feed(b"c\ntwo one\n"));
    assert_eq!(look.finish().unwrap().number, Some(6));
}

#[test]
fn a_long_line_is_cut_around_the_match_and_marked() {
    let text = format!("{}\tné{} end", "é".repeat(5000), "edle".to_owned() + &"x".repeat(5000));
    let line = wanted("text:needle néedle").find(text.as_bytes());
    assert_eq!(line, None);
    let line = wanted("text:néedle dle").find(text.as_bytes()).unwrap();
    assert!(line.text.starts_with("…éé") && line.text.chars().count() <= SHOWN + 1);
    let marked: Vec<&str> = line.marks.iter().map(|(from, to)| &line.text[*from..*to]).collect();
    assert_eq!(marked, ["néedle"]);
    assert!(!line.text.contains('\t'), "no letters that cannot be drawn");
}

#[test]
fn bytes_that_are_no_text_do_no_harm() {
    let line = wanted("text:b").find(&[0xFF, b'b', 0xE2, 0x82]).unwrap();
    assert_eq!(line.text, "\u{FFFD}b\u{FFFD}");
}
