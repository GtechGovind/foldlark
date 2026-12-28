use super::*;
use crate::operations::{Task, test_place::Place};

#[test]
fn a_new_file_has_no_older_copies() {
    let place = Place::new();
    assert_eq!(Versions.list(place.file("a.txt", "1")).unwrap().next_blocking(), Some(Ok(Vec::new())));
}

#[test]
fn an_older_copy_comes_back_next_to_the_current_file() {
    let place = Place::new();
    let (current, old) = (place.file("a/letter.txt", "new"), place.file("backup/letter.txt", "old"));
    let to = current.with_file_name("letter (2026-12-01 10.00).txt");
    let ran = place.run(Task::Again { items: vec![(old, to)], moving: false });
    assert_eq!(ran.summary.done, 1);
    assert_eq!(place.tree("a"), ["letter (2026-12-01 10.00).txt=old", "letter.txt=new"]);
    assert_eq!(place.run(Task::Undo(None)).summary.done, 1);
    assert_eq!(place.tree("a"), ["letter.txt=new"]);
}
