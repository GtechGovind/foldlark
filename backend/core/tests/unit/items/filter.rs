use super::super::names::tests::{file, folder};
use super::*;

fn left<'a>(text: &str, items: &'a [Item]) -> Vec<&'a str> {
    let sorted: Vec<usize> = (0..items.len()).collect();
    let filtered = Filter::new(text).unwrap().apply(items, &sorted, Show::default(), &|| false).unwrap();
    assert_eq!(filtered.visible.len() + filtered.filtered_out, items.len());
    filtered.visible.into_iter().map(|row| items[row].name.as_str()).collect()
}

#[test]
fn words_wildcards_and_regex_all_work() {
    let items = [folder("Holiday 2024"), file("holiday-01.JPG"), file("notes+(1).txt"), file("ÉTÉ.jpg")];
    for (text, names) in [
        ("", &["Holiday 2024", "holiday-01.JPG", "notes+(1).txt", "ÉTÉ.jpg"][..]),
        ("  ", &["Holiday 2024", "holiday-01.JPG", "notes+(1).txt", "ÉTÉ.jpg"]),
        ("*.*", &["Holiday 2024", "holiday-01.JPG", "notes+(1).txt", "ÉTÉ.jpg"]),
        ("HOLI", &["Holiday 2024", "holiday-01.JPG"]),
        ("jpg day", &["holiday-01.JPG"]),
        ("+(", &["notes+(1).txt"]),
        ("été", &["ÉTÉ.jpg"]),
        ("*.jpg", &["holiday-01.JPG", "ÉTÉ.jpg"]),
        ("???.jpg", &["ÉTÉ.jpg"]),
        ("*+(?).*", &["notes+(1).txt"]),
        ("*day*", &["Holiday 2024", "holiday-01.JPG"]),
        ("*", &["Holiday 2024", "holiday-01.JPG", "notes+(1).txt", "ÉTÉ.jpg"]),
        ("holiday*", &["Holiday 2024", "holiday-01.JPG"]),
        ("*.jp", &[]),
        (r"/\d{2}\.jpg$/", &["holiday-01.JPG"]),
        (r"/^é/", &["ÉTÉ.jpg"]),
        ("//", &["Holiday 2024", "holiday-01.JPG", "notes+(1).txt", "ÉTÉ.jpg"]),
    ] {
        assert_eq!(left(text, &items), names, "{text}");
    }
}

#[test]
fn a_half_typed_regex_is_a_value_the_caller_can_ignore() {
    for text in ["/", "/a", "/(a", "/(a/", "/[/", "/a{99999}{99999}/"] {
        let error = Filter::new(text).unwrap_err();
        assert_eq!(error.code(), "bad_regex", "{text}");
    }
}

#[test]
fn hidden_and_system_items_have_their_own_switch() {
    let items = [
        file("plain"),
        Item { hidden: true, ..file("hidden") },
        Item { hidden: true, system: true, ..file("protected") },
        Item { system: true, ..folder("own icon") },
    ];
    let shown = |hidden, system| {
        let filtered = Filter::default().apply(&items, &[0, 1, 2, 3], Show { hidden, system }, &|| false).unwrap();
        assert_eq!(filtered.filtered_out, 0);
        filtered.visible
    };
    assert_eq!(shown(false, false), [0, 3]);
    assert_eq!(shown(true, false), [0, 1, 3]);
    assert_eq!(shown(false, true), [0, 2, 3]);
    assert_eq!(shown(true, true), [0, 1, 2, 3]);
}

#[test]
fn the_sorted_order_is_kept_and_work_can_be_stopped() {
    let items = [file("b1"), file("x"), file("b2")];
    let filter = Filter::new("b").unwrap();
    let filtered = filter.apply(&items, &[2, 1, 0], Show::default(), &|| false).unwrap();
    assert_eq!(filtered, Filtered { visible: vec![2, 0], filtered_out: 1 });
    assert_eq!(filter.apply(&items, &[2, 1, 0], Show::default(), &|| true), None);
}
