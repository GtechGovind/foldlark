use super::super::names::tests::{file, folder};
use super::*;
use std::{cell::Cell, time::Duration};

fn sorted(items: &[Item], by: SortBy, descending: bool) -> Vec<&str> {
    let rows = sort_items(items, SortOrder { by, descending, ..SortOrder::default() }, &|| false).unwrap();
    rows.into_iter().map(|row| items[row].name.as_str()).collect()
}

#[test]
fn names_are_in_natural_order_with_folders_first() {
    let items = [
        file("file10.txt"),
        file("File2.txt"),
        folder("zoo"),
        file("file 1.txt"),
        file("été"),
        folder("album 12"),
        file("_first"),
        folder("album 3"),
        file("file2b"),
        file("1"),
    ];
    let folders = ["album 3", "album 12", "zoo"];
    let files = ["_first", "1", "file 1.txt", "File2.txt", "file2b", "file10.txt", "été"];
    assert_eq!(sorted(&items, SortBy::Name, false), [&folders[..], &files[..]].concat());
    let backwards = |names: &[&'static str]| names.iter().rev().copied().collect::<Vec<_>>();
    assert_eq!(sorted(&items, SortBy::Name, true), [backwards(&folders), backwards(&files)].concat());
}

#[test]
fn other_columns_fall_back_to_the_name() {
    let day = |days: u64| Some(UNIX_EPOCH + Duration::from_secs(days * 86_400));
    let old = Some(UNIX_EPOCH - Duration::from_secs(86_400));
    let items = [
        Item { size: 5, modified: day(2), ..file("c.txt") },
        Item { size: 5, modified: day(2), ..file("b.JPG") },
        Item { size: 9, modified: old, ..file("a.txt") },
        Item { size: 0, modified: None, ..file("d.jpg") },
        Item { modified: day(9), ..folder("z.a") },
        Item { modified: day(9), ..folder("y.b") },
    ];
    assert_eq!(sorted(&items, SortBy::Date, false), ["y.b", "z.a", "d.jpg", "a.txt", "b.JPG", "c.txt"]);
    assert_eq!(sorted(&items, SortBy::Date, true), ["y.b", "z.a", "b.JPG", "c.txt", "a.txt", "d.jpg"]);
    assert_eq!(sorted(&items, SortBy::Size, false), ["y.b", "z.a", "d.jpg", "b.JPG", "c.txt", "a.txt"]);
    assert_eq!(sorted(&items, SortBy::Size, true), ["y.b", "z.a", "a.txt", "b.JPG", "c.txt", "d.jpg"]);
    assert_eq!(sorted(&items, SortBy::Type, false), ["y.b", "z.a", "b.JPG", "d.jpg", "a.txt", "c.txt"]);
    assert_eq!(sorted(&items, SortBy::Type, true), ["y.b", "z.a", "a.txt", "c.txt", "b.JPG", "d.jpg"]);
}

#[test]
fn a_second_column_decides_between_equal_items() {
    let sized = |name: &str, size| Item { size, ..file(name) };
    let items =
        [sized("a.txt", 1), sized("file10.jpg", 9), sized("b.txt", 5), sized("file2.jpg", 9), sized("c.jpg", 2)];
    let show = |by, descending| {
        let order = SortOrder { by: SortBy::Type, then: Some(Column { by, descending }), ..SortOrder::default() };
        let rows = sort_items(&items, order, &|| false).unwrap();
        rows.into_iter().map(|row| items[row].name.as_str()).collect::<Vec<_>>()
    };
    assert_eq!(show(SortBy::Size, true), ["file2.jpg", "file10.jpg", "c.jpg", "b.txt", "a.txt"]);
    assert_eq!(show(SortBy::Size, false), ["c.jpg", "file2.jpg", "file10.jpg", "a.txt", "b.txt"]);
    assert_eq!(show(SortBy::Name, true), ["file10.jpg", "file2.jpg", "c.jpg", "b.txt", "a.txt"]);
    // The first column again changes nothing.
    assert_eq!(show(SortBy::Type, true), sorted(&items, SortBy::Type, false));
}

#[test]
fn equal_values_keep_their_order_however_the_items_arrive() {
    let mut items: Vec<Item> =
        (0..200).map(|number| Item { size: number % 3, ..file(&format!("{number}.txt")) }).collect();
    let order = |then| SortOrder { by: SortBy::Size, then, ..SortOrder::default() };
    let second = Some(Column { by: SortBy::Date, descending: true });
    for order in [order(None), order(second)] {
        let names = |items: &[Item]| {
            let rows = sort_items(items, order, &|| false).unwrap();
            rows.into_iter().map(|row| items[row].name.clone()).collect::<Vec<_>>()
        };
        let before = names(&items);
        items.reverse();
        assert_eq!(names(&items), before);
        items.rotate_left(77);
        assert_eq!(names(&items), before);
    }
}

#[test]
fn folders_can_be_sorted_among_the_files() {
    let items = [file("c.txt"), folder("b"), file("a.txt"), folder("d")];
    for (descending, expected) in [(false, ["a.txt", "b", "c.txt", "d"]), (true, ["d", "c.txt", "b", "a.txt"])] {
        let order = SortOrder { by: SortBy::Name, descending, folders_first: false, ..SortOrder::default() };
        let rows = sort_items(&items, order, &|| false).unwrap();
        assert_eq!(rows.iter().map(|&row| items[row].name.as_str()).collect::<Vec<_>>(), expected);
    }
}

#[test]
fn equal_items_keep_the_order_they_came_in() {
    // More than one piece, so joining the pieces is tested too.
    let items: Vec<Item> = (0..PIECE * 2 + 10).map(|n| file(if n % 2 == 0 { "b" } else { "a" })).collect();
    for descending in [false, true] {
        let rows = sort_items(&items, SortOrder { descending, ..SortOrder::default() }, &|| false).unwrap();
        let (first, second) = rows.split_at(items.len() / 2);
        assert!(first.is_sorted() && second.is_sorted());
        assert_eq!(items[first[0]].name, if descending { "b" } else { "a" });
    }
}

#[test]
fn sorting_can_be_stopped() {
    assert_eq!(sort_items(&[file("a")], SortOrder::default(), &|| true), None);
    assert_eq!(sort_items(&[], SortOrder::default(), &|| false), Some(Vec::new()));
    // Leaving a huge folder must also stop the joining at the end.
    let items = vec![file("a"); PIECE * 4];
    let looks = Cell::new(0);
    let stop_at = |last| {
        looks.set(0);
        sort_items(&items, SortOrder::default(), &|| looks.replace(looks.get() + 1) == last)
    };
    assert!(stop_at(usize::MAX).is_some());
    let joining = looks.get() - 1;
    assert_eq!(joining, items.len().div_ceil(STEP) + 4 + 2);
    assert_eq!(stop_at(joining), None);
}
