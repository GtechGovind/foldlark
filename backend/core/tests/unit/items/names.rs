use super::*;

pub fn file(name: &str) -> Item {
    Item {
        name: name.into(),
        kind: ItemKind::File,
        size: 0,
        modified: None,
        hidden: false,
        system: false,
        cloud_only: false,
    }
}

pub fn folder(name: &str) -> Item {
    Item { kind: ItemKind::Folder, ..file(name) }
}

#[test]
fn endings_are_hidden_only_where_there_is_one() {
    for (name, shown) in
        [("photo.jpg", "photo"), ("a.tar.gz", "a.tar"), (".gitignore", ".gitignore"), ("odd.", "odd."), ("né.é", "né")]
    {
        assert_eq!(file(name).shown_name(false), shown);
        assert_eq!(file(name).shown_name(true), name);
    }
    assert_eq!(folder("version.2").shown_name(false), "version.2");
}

#[test]
fn numbers_of_any_length_sort_by_value() {
    let text = |name: &str| {
        let mut out = Vec::new();
        push_sort_text(name, &mut out);
        out
    };
    let lengths = [1, 2, 254, 255, 256, 509, 510, 511];
    let numbers: Vec<_> = lengths.iter().map(|&digits| text(&"9".repeat(digits))).collect();
    assert!(numbers.is_sorted());
    assert_eq!(text("a007"), text("A7"));
    assert!(text("a0") < text("a1"));
}
