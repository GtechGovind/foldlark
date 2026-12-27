use super::super::names::tests::file;
use super::*;

#[test]
fn letters_build_a_word_and_a_pause_starts_a_new_one() {
    let items = ["apple", "Banana", "bird", "Blue", "Élan"].map(file);
    let rows = [0, 1, 2, 3, 4];
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut jump = Jump::default();
    let mut type_at = |ms, letters, focused| jump.letters(letters, at(ms), &items, &rows, focused);
    assert_eq!(type_at(0, "b", None), Some(1));
    assert_eq!(type_at(300, "i", Some(1)), Some(2));
    assert_eq!(type_at(600, "x", Some(2)), None);
    // The same letter goes on to the next name and around to the top.
    assert_eq!(type_at(2000, "b", Some(2)), Some(3));
    assert_eq!(type_at(2300, "b", Some(3)), Some(1));
    assert_eq!(type_at(2600, "B", Some(1)), Some(2));
    assert_eq!(type_at(4000, "é", Some(2)), Some(4));
    assert_eq!(type_at(6000, "e", Some(4)), None);
}

#[test]
fn only_visible_rows_are_found() {
    let items = ["a1", "b", "a2"].map(file);
    let mut jump = Jump::default();
    assert_eq!(jump.letters("a", Instant::now(), &items, &[1, 2], Some(7)), Some(1));
    assert_eq!(Jump::default().letters("a", Instant::now(), &items, &[], None), None);
    assert_eq!(Jump::default().letters("", Instant::now(), &items, &[1, 2], None), None);
}
