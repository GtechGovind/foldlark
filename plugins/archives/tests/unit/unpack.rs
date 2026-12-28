use super::*;

#[test]
fn links_are_followed_only_inside() {
    assert_eq!(resolve("a/b/link", "../c.txt").as_deref(), Some("a/c.txt"));
    assert_eq!(resolve("link", "./c.txt").as_deref(), Some("c.txt"));
    for out in ["../c.txt", "a/../../c.txt", "/etc/passwd", r"\\server\c", "C:c.txt", "c.txt:hidden", "."] {
        assert_eq!(resolve("link", out), None, "{out}");
    }
}

#[test]
fn only_the_wanted_entries_get_a_place() {
    let wanted = Wanted::new(Some(vec!["a/b".into(), "a/c.txt".into()]), "a".into());
    assert_eq!(wanted.place("A/b/deep/x.txt"), Some("b/deep/x.txt"));
    assert_eq!(wanted.place("a/c.txt"), Some("c.txt"));
    assert_eq!(wanted.place("a/other.txt"), None);
    assert_eq!(wanted.place("a"), None);
    assert_eq!(Wanted::new(None, String::new()).place("x"), Some("x"));
}

#[test]
fn dates_before_1970_work() {
    assert_eq!(date((-10, 0)), UNIX_EPOCH - Duration::from_secs(10));
    assert_eq!(date((i64::MAX, 0)), UNIX_EPOCH);
}
