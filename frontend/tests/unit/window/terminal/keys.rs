use super::*;

fn press(keys: &'static str) -> Option<Key> {
    meaning(&Keystroke::parse(keys).unwrap(), false, &KeyMap::default())
}

fn sent(keys: &'static str) -> String {
    match press(keys) {
        Some(Key::Send(codes)) => codes,
        other => panic!("{keys}: {other:?}"),
    }
}

#[test]
fn keys_send_the_codes_of_a_terminal() {
    let codes = [
        ("enter", "\r"),
        ("tab", "\t"),
        ("shift-tab", "\u{1b}[Z"),
        ("escape", "\u{1b}"),
        ("backspace", "\u{7f}"),
        ("ctrl-backspace", "\u{8}"),
        ("up", "\u{1b}[A"),
        ("ctrl-left", "\u{1b}[1;5D"),
        ("shift-end", "\u{1b}[1;2F"),
        ("delete", "\u{1b}[3~"),
        ("ctrl-delete", "\u{1b}[3;5~"),
        ("f1", "\u{1b}OP"),
        ("f5", "\u{1b}[15~"),
        ("ctrl-a", "\u{1}"),
        ("ctrl-r", "\u{12}"),
        ("ctrl-[", "\u{1b}"),
        ("alt-f", "\u{1b}f"),
        ("alt-shift-f", "\u{1b}F"),
    ];
    for (keys, code) in codes {
        assert_eq!(sent(keys), code, "{keys}");
    }
    assert_eq!(meaning(&Keystroke::parse("up").unwrap(), true, &KeyMap::default()), Some(Key::Send("\u{1b}OA".into())));
}

#[test]
fn letters_come_as_text_and_the_window_keeps_its_own_keys() {
    for keys in ["a", "shift-a", "space", "1", "ü", "win-r"] {
        assert_eq!(press(keys), None, "{keys}");
    }
    assert_eq!(press("ctrl-c"), Some(Key::CopyOrStop));
    assert_eq!(press("ctrl-shift-c"), Some(Key::Copy));
    assert_eq!((press("ctrl-v"), press("shift-insert")), (Some(Key::Paste), Some(Key::Paste)));
    assert_eq!((press("shift-pageup"), press("shift-pagedown")), (Some(Key::Page(1)), Some(Key::Page(-1))));
    // Without this one, the keyboard could not leave the terminal.
    assert_eq!(press("ctrl-j"), Some(Key::Run(ActionId::ShowTerminal)));
    assert_eq!(press("ctrl-tab"), Some(Key::Run(ActionId::NextTab)));
    assert_eq!(press("ctrl-shift-t"), Some(Key::Run(ActionId::ReopenTab)));
}
