use super::super::{Selection, names::tests::file};
use super::*;

#[test]
fn rows_follow_their_items() {
    let mut items: Vec<Item> = ["a", "b", "c", "d"].map(file).into();
    let mut rows = vec![3, 2, 1, 0];
    // A position twice, or one that does not exist, changes nothing more.
    let places = remove_items(&mut items, &[1, 1, 9]);
    move_rows(&mut rows, &places);
    assert_eq!(places, [Some(0), None, Some(1), Some(2)]);
    assert_eq!(rows.iter().map(|&row| items[row].name.as_str()).collect::<Vec<_>>(), ["d", "c", "a"]);
}

#[test]
fn items_that_vanish_leave_the_selection_and_no_other_file_joins() {
    let mut items: Vec<Item> = ["a", "b", "c", "d", "e", "f"].map(file).into();
    let mut rows = vec![5, 4, 3, 2, 1, 0];
    let mut selection = Selection::default();
    selection.click(&rows, 1); // e
    selection.toggle(&rows, 4); // b
    selection.start_box(true);
    selection.drag_box(&rows, [2]); // d
    let places = remove_items(&mut items, &[0, 1]);
    move_rows(&mut rows, &places);
    selection.items_moved(&places);
    let names = |s: &Selection, items: &[Item]| s.save(items).names;
    assert_eq!(names(&selection, &items), ["d", "e"]);
    assert_eq!((selection.count(), selection.focused_row(&rows)), (2, None));
    // The box that is still going on also follows. An item that arrives is not selected.
    items.push(file("g"));
    rows.push(4);
    selection.drag_box(&rows, []);
    assert_eq!(names(&selection, &items), ["e"]);
}
