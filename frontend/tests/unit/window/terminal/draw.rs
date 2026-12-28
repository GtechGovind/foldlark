use super::*;

fn line(text: &str) -> Vec<Cell> {
    let cell = |letter| Cell { letter, marks: None, look: Look::default(), is_right_half: false };
    text.chars()
        .flat_map(|letter| {
            let is_wide = u32::from(letter) > 0x3000;
            let right = Cell { is_right_half: true, ..cell(' ') };
            [Some(cell(letter)), is_wide.then_some(right)].into_iter().flatten()
        })
        .collect()
}

fn cut(line: &[Cell]) -> Vec<(usize, String, usize)> {
    pieces(0, line).into_iter().map(|piece| (piece.at.column, piece.text, piece.width)).collect()
}

#[test]
fn every_letter_stands_in_its_own_place() {
    assert_eq!(cut(&line("ab cd  ")), [(0, "ab cd  ".into(), 7)]);
    // Letters of other fonts have another width, so what follows them starts anew.
    let expected = [(0, "a".to_owned(), 1), (1, "日".into(), 2), (3, "é".into(), 1), (4, "bc".into(), 2)];
    assert_eq!(cut(&line("a日ébc")), expected);
}

#[test]
fn a_new_look_starts_a_new_piece_and_nothing_is_drawn_for_nothing() {
    let mut cells = line("abcd      ");
    cells[1].look.color = Color::Named(1);
    cells[2].look.color = Color::Named(1);
    assert_eq!(cut(&cells), [(0, "a".into(), 1), (1, "bc".into(), 2), (3, "d      ".into(), 7)]);
    assert!(cut(&line("        ")).is_empty());
    let mut bar = line("  ");
    bar.iter_mut().for_each(|cell| cell.look.back = Color::Named(4));
    assert_eq!(cut(&bar).len(), 1);
}
