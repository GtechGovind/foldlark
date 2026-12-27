use super::*;

#[test]
fn a_theme_comes_back_as_it_was_written() {
    let mut theme = ThemeFile { name: "Evening ü".into(), dark: true, ..ThemeFile::default() };
    theme.set("panel", 0x21_3047);
    let read = ThemeFile::read(theme.write().as_bytes()).unwrap();
    assert_eq!((&read, read.color("panel"), read.color("text")), (&theme, Some(0x21_3047), None));
}

#[test]
fn a_mistake_says_what_is_wrong() {
    let read = |text: &str| ThemeFile::read(text.as_bytes());
    assert_eq!(read(r##"{"colors": {"panel": "#abc"}}"##).unwrap().color("panel"), Some(0xAA_BBCC));
    assert_eq!(read("{").unwrap_err(), ThemeError::Broken);
    assert_eq!(read("[]").unwrap_err(), ThemeError::Broken);
    for color in ["red", "#12345", "#+12345", "#ü12", ""] {
        assert_eq!(read(&format!(r#"{{"colors": {{"x": "{color}"}}}}"#)).unwrap_err(), ThemeError::BadColor, "{color}");
    }
    assert_eq!(ThemeFile::read(&vec![b' '; MOST_BYTES + 1]).unwrap_err(), ThemeError::TooLarge);
    // A byte-order mark, and a colour from a newer version.
    let newer = read("\u{FEFF}{\"colors\": {\"of_the_future\": \"#000000\"}, \"more\": 1}").unwrap();
    assert_eq!(newer.color("of_the_future"), Some(0));
}
