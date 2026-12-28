use std::{fs, os::windows::fs::MetadataExt};

use backend_core::operations::edits::{Field, ON};

use super::{test_place::Place, *};

const HIDDEN: u32 = 2;

fn is_hidden(path: &Path) -> bool {
    path.metadata().unwrap().file_attributes() & HIDDEN != 0
}

fn hide(items: Vec<ItemPath>, on: bool, inside: bool) -> Task {
    Task::Edit { items, changes: vec![(Field::Hidden, on.then(|| ON.to_owned()))], inside }
}

#[test]
fn many_files_change_at_once_and_undo_gives_each_its_own_value_back() {
    let place = Place::new();
    let (one, two) = (place.file("one.txt", "1"), place.file("two.txt", "2"));
    assert_eq!(place.run(hide(vec![one.clone()], true, false)).summary.done, 1);
    // One of them is hidden already.
    let ran = place.run(hide(vec![one.clone(), two.clone()], true, false));
    assert_eq!((ran.summary.done, ran.summary.failed), (1, 0));
    assert!(is_hidden(&one) && is_hidden(&two));
    place.run(Task::Undo(None));
    assert!(is_hidden(&one) && !is_hidden(&two));
    place.run(Task::Redo(None));
    assert!(is_hidden(&two));
    assert_eq!(place.history().entries.len(), 2);
}

#[test]
fn nothing_is_saved_when_nothing_is_different() {
    let place = Place::new();
    let file = place.file("a.txt", "1");
    assert_eq!(place.run(hide(vec![file], false, false)).summary, Summary::default());
    assert!(place.history().entries.is_empty());
}

#[test]
fn everything_inside_a_folder_changes_only_when_asked() {
    let place = Place::new();
    let (folder, file) = (place.folder("in"), place.file("in/deep/a.txt", "1"));
    place.run(hide(vec![folder.clone()], true, false));
    assert!(is_hidden(&folder) && !is_hidden(&file));
    assert_eq!(place.run(hide(vec![folder.clone()], true, true)).summary.done, 2);
    assert!(is_hidden(&file));
    place.run(Task::Undo(None));
    assert!(is_hidden(&folder) && !is_hidden(&file));
}

#[test]
fn a_file_that_cannot_change_is_told_and_can_be_tried_again() {
    let place = Place::new();
    let (good, bad) = (place.file("a.txt", "1"), place.path("gone.txt"));
    let task = hide(vec![good.clone(), bad.clone()], true, false);
    let ran = place.run(task.clone());
    assert_eq!((ran.summary.done, ran.failures.len()), (1, 1));
    assert_eq!((&ran.failures[0].path, ran.failures[0].code), (&bad, "not_found"));
    assert_eq!(retry(&task, &ran.failures), Some(hide(vec![bad.clone()], true, false)));
    place.file("gone.txt", "2");
    assert_eq!(place.run(retry(&task, &ran.failures).unwrap()).summary.done, 1);
}

#[test]
fn undo_asks_when_the_value_was_changed_again() {
    let place = Place::new();
    let file = place.file("a.txt", "1");
    let mark = |text: &str| fs::write(format!("{}:Zone.Identifier", file.display()), text).unwrap();
    mark("ZoneId=3");
    let unblock = Task::Edit { items: vec![file.clone()], changes: vec![(Field::Origin, None)], inside: false };
    place.run(unblock);
    mark("ZoneId=4");
    let ran = place.run_with(Task::Undo(None), |_| Reply::No);
    assert!(matches!(ran.questions[..], [Question::Undo { problem: UndoProblem::Changed, .. }]));
    assert_eq!(place.read("a.txt:Zone.Identifier"), "ZoneId=4");
    place.run_with(Task::Undo(None), |_| Reply::Yes);
    assert_eq!(place.read("a.txt:Zone.Identifier"), "ZoneId=3");
}
