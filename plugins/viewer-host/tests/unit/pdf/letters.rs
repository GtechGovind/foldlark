use super::*;
use crate::samples;

fn lines(content: &str) -> Vec<Line> {
    let store = Store::new(samples::pdf_of(&samples::pages(&[content]), ""), "").unwrap();
    read(&store.pages()[0], &store)
}

fn texts(content: &str) -> Vec<String> {
    lines(content).into_iter().map(|line| line.text).collect()
}

#[test]
fn letters_have_their_place() {
    let line = &lines("BT /F1 10 Tf 20 50 Td (Hi) Tj ET")[0];
    assert_eq!(line.text, "Hi");
    let expected = [0.1, 0.1 + 0.722 * 10. / 200., 0.1 + (0.722 + 0.222) * 10. / 200.];
    assert!(line.edges.iter().zip(expected).all(|(edge, expected)| (edge - expected).abs() < 1e-4), "{line:?}");
    assert!(line.top < 0.5 && line.bottom > 0.5 && line.bottom - line.top < 0.11, "{line:?}");
}

#[test]
fn gaps_become_spaces_and_rows_become_lines() {
    assert_eq!(
        texts("BT /F1 10 Tf 10 80 Td [(Wo) 20 (rd) -300 (next)] TJ 0 -12 Td (below) Tj ET"),
        ["Word next", "below"]
    );
    assert_eq!(texts("BT /F1 10 Tf 12 TL 10 80 Td (one) Tj T* (two) Tj (three) ' ET"), ["one", "two", "three"]);
    // Far apart, as in a table.
    assert_eq!(texts("BT /F1 10 Tf 10 80 Td (left) Tj 100 0 Td (right) Tj ET"), ["left", "right"]);
}

#[test]
fn saved_states_come_back() {
    let line = &lines("q 2 0 0 2 0 0 cm Q BT /F1 10 Tf 1 0 0 1 100 50 Tm (x) Tj ET")[0];
    assert!((line.edges[0] - 0.5).abs() < 1e-4);
}

#[test]
fn letters_outside_and_pictures_are_left_out() {
    assert!(texts("BT /F1 10 Tf 500 50 Td (far) Tj ET").is_empty());
    assert_eq!(texts("BI /W 1 ID (no) Tj EI BT /F1 10 Tf 9 9 Td (yes) Tj ET"), ["yes"]);
}

#[test]
fn a_turned_page_has_its_letters_where_they_are_seen() {
    let mut objects = samples::pages(&["BT /F1 10 Tf 0 90 Td (x) Tj ET"]);
    objects[3] = b"<</Type/Page/Parent 2 0 R/Contents 5 0 R/Rotate 90>>".to_vec();
    let store = Store::new(samples::pdf_of(&objects, ""), "").unwrap();
    let line = &read(&store.pages()[0], &store)[0];
    // The upper left corner is now the upper right one.
    assert!(line.edges[0] > 0.85 && line.top < 0.1, "{line:?}");
}

#[test]
fn drawings_that_contain_themselves_come_to_an_end() {
    let mut objects = samples::pages(&["/X Do"]);
    objects[1] =
        b"<</Type/Pages/Kids[4 0 R]/MediaBox[0 0 200 100]/Resources<</XObject<</X 6 0 R>>/Font<</F1 3 0 R>>>>>>"
            .to_vec();
    objects.push(samples::stream("/Subtype/Form/Matrix[1 0 0 1 5 0]", b"BT /F1 5 Tf 9 9 Td (in) Tj ET /X Do"));
    let store = Store::new(samples::pdf_of(&objects, ""), "").unwrap();
    assert!(read(&store.pages()[0], &store)[0].text.starts_with("in"));
}
