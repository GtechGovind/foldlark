use super::*;

fn ignored(list: &str, path: &str) -> bool {
    let rules = Rules { around: None, skip: 0, patterns: parse(list) };
    rules.ignore(path.trim_end_matches('/').as_bytes(), path.ends_with('/'))
}

#[test]
fn patterns() {
    let cases = [
        ("*.log", "a.log", true),
        ("*.log", "deep/inside/A.LOG", true),
        ("*.log", "a.log.txt", false),
        ("/build", "build", true),
        ("/build", "src/build", false),
        ("build/", "src/build/", true),
        ("build/", "src/build", false),
        ("doc/*.txt", "doc/a.txt", true),
        ("doc/*.txt", "doc/more/a.txt", false),
        ("doc/**/a.txt", "doc/a.txt", true),
        ("doc/**/a.txt", "doc/x/y/a.txt", true),
        ("doc/**/a.txt", "doc/xa.txt", false),
        ("**/foo", "foo", true),
        ("**/foo", "a/b/foo", true),
        ("**/foo", "a/bfoo", false),
        ("**/a/b", "x/a/b", true),
        ("abc/**", "abc/x/y", true),
        ("abc/**", "abc/", false),
        ("a?c", "abc", true),
        ("a?c", "a/c", false),
        ("a[0-9]c", "a5c", true),
        ("a[!0-9]c", "a5c", false),
        ("a[]]c", "a]c", true),
        ("a[[:digit:]x]c", "axc", true),
        ("a[b", "a[b", false),
        (r"\#note", "#note", true),
        (r"\!note", "!note", true),
        ("# a comment", "# a comment", false),
        ("name   ", "name", true),
        ("name\\ ", "name ", true),
        ("a**b", "axxb", true),
        ("*", "anything", true),
        ("*a*b*c", "xxaxxbxxc", true),
        ("Ünï*", "Ünïcode", true),
        ("", "a", false),
        ("/", "a/", false),
    ];
    for (list, path, expected) in cases {
        assert_eq!(ignored(list, path), expected, "{list:?} and {path:?}");
    }
}

#[test]
fn the_last_line_that_fits_counts() {
    assert!(!ignored("*.log\n!keep.log", "keep.log"));
    assert!(ignored("!keep.log\r\n*.log\r\n", "keep.log"));
    // Editors on Windows put a mark in front of the first line.
    assert!(ignored("\u{FEFF}*.log", "a.log"));
}

#[test]
fn closer_folders_come_first() {
    let outer = Arc::new(Rules { around: None, skip: 0, patterns: parse("*.log\n/sub/only.txt") });
    let inner = Rules { around: Some(outer), skip: 4, patterns: parse("!a.log\n/b.txt") };
    assert!(!inner.ignore(b"sub/a.log", false));
    assert!(inner.ignore(b"sub/c.log", false));
    assert!(inner.ignore(b"sub/b.txt", false));
    assert!(!inner.ignore(b"sub/deep/b.txt", false));
    assert!(inner.ignore(b"sub/only.txt", false));
}

#[test]
fn a_hostile_pattern_is_not_slow() {
    let started = std::time::Instant::now();
    let list = "a*".repeat(200) + "b";
    assert!(!ignored(&list, &"a".repeat(2000)));
    assert!(!ignored(&("**/".repeat(200) + "b"), &"a/".repeat(1000)));
    assert!(started.elapsed().as_secs() < 5);
}
