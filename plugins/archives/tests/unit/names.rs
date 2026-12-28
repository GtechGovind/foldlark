use super::*;

#[test]
fn names_that_lead_out_are_refused() {
    let out = [
        r"..\..\evil.exe",
        "../evil.exe",
        "a/../../evil.exe",
        "/etc/passwd",
        r"\evil.exe",
        r"\\server\share\evil.exe",
        r"C:\evil.exe",
        "C:evil.exe",
        "a/D:/evil.exe",
        "file.txt:hidden.exe",
        "file.txt::$DATA",
    ];
    for name in out {
        assert_eq!(clean(name), Err(UNSAFE), "{name}");
    }
    for name in ["CON", "nul.txt", "a/COM1", "aux/b.txt", "Lpt9.tar.gz", "CONIN$"] {
        assert_eq!(clean(name), Err(DEVICE), "{name}");
    }
    assert_eq!(clean(&"a".repeat(300)), Err(TOO_LONG));
    assert_eq!(clean(&"a/".repeat(20_000)), Err(TOO_LONG));
    assert_eq!(clean(&"a/".repeat(251)), Err(TOO_LONG));
    assert!(clean(&"a/".repeat(250)).is_ok());
}

#[test]
fn harmless_names_are_kept_or_repaired() {
    assert_eq!(clean("a/b c.txt").unwrap(), "a/b c.txt");
    assert_eq!(clean(r".\a\\b/").unwrap(), "a/b");
    assert_eq!(clean("./").unwrap(), "");
    assert_eq!(clean("what?.txt").unwrap(), "what_.txt");
    // Windows would write to "evil.exe" and "..".
    assert_eq!(clean("evil.exe. ").unwrap(), "evil.exe__");
    assert_eq!(clean("a/.. /b").unwrap(), "a/___/b");
    assert_eq!(clean("grüße/日本.txt").unwrap(), "grüße/日本.txt");
}

#[test]
fn two_entries_never_share_a_name() {
    let mut names = Names::default();
    let mut give = |name: &str, kind| names.give(name, kind);
    assert_eq!(give("a/one.txt", ItemKind::File).unwrap(), "a/one.txt");
    assert_eq!(give("A/ONE.txt", ItemKind::File).unwrap(), "A/ONE (2).txt");
    assert_eq!(give("a/one.txt", ItemKind::File).unwrap(), "a/one (3).txt");
    assert_eq!(give("a", ItemKind::Folder).unwrap(), "a");
    assert_eq!(give("a", ItemKind::File), Err(TWICE));
    assert_eq!(give("a/one.txt/two", ItemKind::File), Err(TWICE));
    assert_eq!(give("a/one.txt", ItemKind::Folder), Err(TWICE));
}

#[test]
fn finds_what_is_below_a_folder() {
    assert_eq!(below("a/b/c", "a/b"), Some("c"));
    assert_eq!(below("A/b", "a"), Some("b"));
    assert_eq!(below("a", "a"), Some(""));
    assert_eq!(below("ab/c", "a"), None);
    assert_eq!(below("x", ""), Some("x"));
}
