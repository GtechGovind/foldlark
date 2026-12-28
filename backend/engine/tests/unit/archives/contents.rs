use super::*;

fn entry(name: &str, folder: bool, size: u64) -> Entry {
    Entry { name: name.into(), folder, size: Some(size), modified: Some(1_000), locked: false, problem: None }
}

#[test]
fn makes_folders_that_the_archive_does_not_name() {
    let mut contents = Contents::default();
    contents.add(vec![entry("a/b/one.txt", false, 5), entry("A/two.txt", false, 7), entry("a", true, 0)]).unwrap();
    contents.finish(Done::default());
    let names = |folder| contents.children(folder).unwrap().iter().map(|item| item.name.as_str()).collect::<Vec<_>>();
    assert_eq!(names(""), ["a"]);
    assert_eq!(names("a"), ["b", "two.txt"]);
    assert_eq!(names("A/B"), ["one.txt"]);
    assert!(contents.children("a/c").is_none());
    assert!(contents.item("a").unwrap().modified.is_some(), "it got its date later");
    assert!(contents.is_file("a/TWO.txt") && !contents.is_file("a/b"));
    assert_eq!(contents.amount(""), Amount { files: 2, folders: 2, bytes: 12 });
    assert_eq!(contents.amount("a/b/one.txt"), Amount { files: 1, folders: 0, bytes: 5 });
}

/// It once took a part of the stack for each folder, and the app ended.
#[test]
fn very_deep_folders_do_no_harm() {
    let mut contents = Contents::default();
    let deep = "a/".repeat(100_000);
    contents.add(vec![entry(&format!("{deep}f"), false, 5)]).unwrap();
    contents.finish(Done::default());
    assert_eq!(contents.amount("a").files, 1);
    assert!(contents.is_file(&format!("{deep}f")));
}

#[test]
fn does_not_trust_the_plugin() {
    for name in ["../evil", "a/../b", r"a\b", "C:/x", "a:b", "CON", "", "a//b", "a."] {
        assert_eq!(Contents::default().add(vec![entry(name, false, 1)]), Err("plugin_broken"), "{name}");
    }
    let mut contents = Contents::default();
    let bad = Entry { problem: Some("archive_unsafe_name".into()), ..entry("../evil", false, 1) };
    contents.add(vec![bad]).unwrap();
    contents.finish(Done::default());
    assert_eq!(contents.problems, [("../evil".into(), "archive_unsafe_name")]);
    assert_eq!(contents.children("").unwrap().len(), 0);
}
