use super::*;

/// Shows `output` on a screen of 10 by 4, one byte after the other as in the worst case.
fn show(output: &str) -> (Screen, Vec<Said>) {
    let (mut screen, mut reader, mut said) = (Screen::new(10, 4), Reader::default(), Vec::new());
    for byte in output.as_bytes() {
        reader.read(&[*byte], &mut screen, &mut |word| said.push(word));
    }
    (screen, said)
}

fn text(output: &str) -> Vec<String> {
    let screen = show(output).0;
    (0..4).map(|at| screen.text(at, 0..10)).collect()
}

#[test]
fn text_goes_where_the_codes_say() {
    assert_eq!(text("ab\r\ncd\u{1b}[1;5Hx\u{1b}[3dy"), ["ab  x", "cd", "     y", ""]);
    assert_eq!(text("abcdef\u{1b}[3D\u{1b}[K"), ["abc", "", "", ""]);
    assert_eq!(text("abcdef\r\u{1b}[2P\u{1b}[1@"), [" cdef", "", "", ""]);
    assert_eq!(text("a\r\nb\r\nc\u{1b}[2;1H\u{1b}[J"), ["a", "", "", ""]);
    assert_eq!(text("a\tb\u{8}c"), ["a       c", "", "", ""]);
    assert_eq!(text("a\u{1b}7bc\u{1b}8x"), ["axc", "", "", ""]);
}

#[test]
fn letters_of_all_languages_arrive_whole() {
    assert_eq!(text("ü€日🙂")[0], "ü€日🙂");
    let (mut screen, mut reader) = (Screen::new(10, 4), Reader::default());
    // Broken text shows a sign for it, and what follows is right again.
    reader.read(b"\xff\xc3a\xe2\x82", &mut screen, &mut |_| {});
    reader.read(b"\xacb", &mut screen, &mut |_| {});
    assert_eq!(screen.text(0, 0..10), "\u{fffd}a€b");
}

#[test]
fn colours_and_styles_are_read() {
    let screen = show("\u{1b}[1;31;104mA\u{1b}[0;38;5;196;48;2;1;2;3mB\u{1b}[7;39;49mC\u{1b}[mD").0;
    let looks: Vec<Look> = screen.line(0).unwrap()[..4].iter().map(|cell| cell.look).collect();
    let own = Look::default();
    assert_eq!(looks[0], Look { color: Color::Named(1), back: Color::Named(12), is_bold: true, ..own });
    assert_eq!(looks[1], Look { color: Color::Rgb(255, 0, 0), back: Color::Rgb(1, 2, 3), ..own });
    assert_eq!((looks[2], looks[3]), (Look { is_inverse: true, ..own }, own));
}

#[test]
fn the_prompt_and_questions_are_heard() {
    let (screen, said) = show("\u{1b}]0;a title\u{7}\u{1b}]133;A\u{7}PS>\u{1b}[c\u{1b}]133;A\u{1b}\\");
    assert_eq!(said, [Said::Prompt, Said::Answer("\u{1b}[?61c"), Said::Prompt]);
    assert_eq!(screen.text(0, 0..10), "PS>");
}

#[test]
fn unknown_and_broken_codes_leave_no_trace() {
    for code in
        ["\u{1b}[>4;1m", "\u{1b}[99z", "\u{1b}(B", "\u{1b}P1$r0m\u{1b}\\", "\u{1b}[?9999h", "\u{1b}[1 q", "\u{1b}="]
    {
        assert_eq!(text(&format!("a{code}b"))[0], "ab", "{code:?}");
    }
    // The largest numbers do no harm.
    let huge = "99999999999999999999";
    for last in "ABCDEFGHJKLMPSTXdr@`mhlnsu".chars() {
        show(&format!("日\u{1b}[{huge};{huge}{last}\u{1b}[?{huge}{last}x\u{1b}[4000{last}y"));
    }
}

#[test]
fn any_bytes_are_read_without_harm() {
    let (mut screen, mut reader) = (Screen::new(7, 3), Reader::default());
    let mut seed = 7_u32;
    for round in 0..60_000 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let signs = b"\x1b[;?0123456789HJKLMPSTXr@mhl\xe6\x97\xa5a \r\n\x08]\x07";
        reader.read(&[signs[(seed >> 16) as usize % signs.len()]], &mut screen, &mut |_| {});
        if round % 500 == 0 {
            screen.resize((seed >> 8) as u16 % 12, (seed >> 20) as u16 % 6);
        }
        let (columns, rows) = screen.size();
        assert!(screen.cursor.column < columns && screen.cursor.row < rows);
        assert!(screen.line(screen.history() + rows - 1).is_some_and(|line| line.len() >= columns));
    }
}
