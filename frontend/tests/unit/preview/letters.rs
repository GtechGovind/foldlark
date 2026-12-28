use super::*;

/// A piece of text whose letters are all equally wide.
fn line(text: &str, left: f32, top: f32) -> Line {
    let edges = (0..=text.chars().count()).map(|at| left + at as f32 * 0.01).collect();
    Line { text: text.into(), edges, top, bottom: top + 0.02 }
}

fn letters() -> Letters {
    Letters::new(vec![line("Hello big world", 0.1, 0.1), line("beside", 0.6, 0.1), line("below", 0.1, 0.2)])
}

#[test]
fn the_nearest_letter_is_found() {
    let letters = letters();
    assert_eq!(letters.nearest(0.1, 0.11, 1.4), Some((0, 0)));
    // The second half of a letter belongs to what comes after it.
    assert_eq!(letters.nearest(0.124, 0.11, 1.4), Some((0, 2)));
    assert_eq!(letters.nearest(0.9, 0.11, 1.4), Some((1, 6)));
    assert_eq!(letters.nearest(0.1, 0.9, 1.4), Some((2, 0)));
    assert_eq!(Letters::new(Vec::new()).nearest(0.5, 0.5, 1.), None);
}

#[test]
fn words_are_found_from_both_sides() {
    let letters = letters();
    for place in 6..=9 {
        assert_eq!(letters.word(0, place), 6..9, "{place}");
    }
    assert_eq!(letters.word(0, 15), 10..15);
    assert_eq!(letters.word(9, 0), 0..0);
}

#[test]
fn text_keeps_its_rows() {
    let letters = letters();
    assert_eq!(letters.text_between((0, 0), None), "Hello big world beside\nbelow");
    assert_eq!(letters.text_between((0, 6), Some((2, 3))), "big world beside\nbel");
    assert_eq!(letters.text_between((1, 1), Some((1, 3))), "es");
    assert_eq!(&*letters.spoken, "Hello big world beside\nbelow");
}

#[test]
fn a_selection_works_in_both_directions() {
    let back = Selection { from: (3, 1, 2), to: (1, 4, 5) };
    assert_eq!((back.first(), back.last(), back.pages()), ((1, 4, 5), (3, 1, 2), 1..=3));
    assert_eq!(back.on(0), None);
    assert_eq!(back.on(1), Some(((4, 5), None)));
    assert_eq!(back.on(2), Some(((0, 0), None)));
    assert_eq!(back.on(3), Some(((0, 0), Some((1, 2)))));
    let nothing = Selection { from: (1, 1, 1), to: (1, 1, 1) };
    assert!(nothing.is_empty() && nothing.on(1).is_none());
    let all = Selection::all(2);
    let text = letters().text_between(all.on(1).unwrap().0, all.on(1).unwrap().1);
    assert_eq!(text, "Hello big world beside\nbelow");
}
