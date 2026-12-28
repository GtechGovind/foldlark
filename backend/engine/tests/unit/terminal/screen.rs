use super::*;

fn screen(columns: u16, rows: u16, lines: &[&str]) -> Screen {
    let mut screen = Screen::new(columns, rows);
    for (at, line) in lines.iter().enumerate() {
        if at > 0 {
            screen.go_to(0, screen.cursor.row);
            screen.line_feed();
        }
        line.chars().for_each(|letter| screen.write(letter));
    }
    screen
}

/// All lines with the history, as text.
fn all(screen: &Screen) -> Vec<String> {
    (0..screen.history() + screen.rows).map(|at| screen.text(at, 0..usize::MAX)).collect()
}

#[test]
fn long_lines_wrap_and_old_ones_can_be_scrolled_to() {
    let screen = screen(4, 2, &["abcdef", "g"]);
    assert_eq!(all(&screen), ["abcd", "ef", "g"]);
    assert_eq!((screen.history(), screen.cursor()), (1, Some(Cursor { column: 1, row: 1 })));
    // A line that is exactly full does not begin a new one yet.
    let screen = self::screen(4, 2, &["abcd"]);
    assert_eq!(screen.cursor, Cursor { column: 3, row: 0 });
    // The memory is not endless.
    let many = vec!["x"; MOST_HISTORY + 50];
    assert_eq!(self::screen(4, 2, &many).history(), MOST_HISTORY);
}

#[test]
fn wide_letters_take_two_places_and_accents_none() {
    let mut screen = screen(5, 2, &["日本語e\u{301}"]);
    assert_eq!(all(&screen), ["日本", "語e\u{301}"]);
    // Half of a wide letter cannot stay.
    screen.go_to(1, 0);
    screen.write('x');
    assert_eq!(screen.text(0, 0..5), " x本");
    let many = screen.cursor;
    (0..1000).for_each(|_| screen.write('\u{301}'));
    assert!(screen.text(0, 0..5).len() < 100 && screen.cursor == many);
}

#[test]
fn another_size_loses_no_text() {
    let mut screen = screen(10, 4, &["one", "two", "three"]);
    screen.resize(6, 2);
    assert_eq!(all(&screen), ["one", "two", "three"]);
    assert_eq!(screen.cursor, Cursor { column: 5, row: 1 });
    screen.resize(12, 5);
    assert_eq!(all(&screen), ["one", "two", "three", "", "", ""]);
    (0..8).for_each(|_| screen.write('x'));
    assert_eq!(screen.text(2, 0..20), "threexxxxxxx");
    // Even nothing at all is one place.
    screen.resize(0, 0);
    screen.write('日');
    assert_eq!(screen.size(), (1, 1));
}

#[test]
fn only_a_region_scrolls() {
    let mut screen = screen(3, 4, &["a", "b", "c", "d"]);
    screen.set_region(1, 2);
    screen.scroll(1);
    assert_eq!(all(&screen), ["a", "c", "", "d"]);
    screen.go_to(0, 1);
    screen.remove_lines(-1);
    assert_eq!(all(&screen), ["a", "", "c", "d"]);
    // Outside of the region nothing happens.
    screen.go_to(0, 3);
    screen.remove_lines(5);
    assert_eq!((all(&screen).len(), screen.text(3, 0..3)), (4, "d".into()));
}

#[test]
fn an_editor_gets_a_screen_of_its_own() {
    let mut screen = screen(6, 3, &["shell"]);
    screen.show_other(true);
    assert_eq!(all(&screen), ["", "", ""]);
    screen.go_to(0, 0);
    "editor".chars().for_each(|letter| screen.write(letter));
    screen.scroll(1);
    screen.resize(8, 2);
    screen.show_other(false);
    assert_eq!(all(&screen), ["shell", ""]);
    assert_eq!(screen.cursor, Cursor { column: 5, row: 0 });
}
