//! Undo and redo on real files. What goes to the Recycle Bin here is taken out again at the end.

use std::{fs, os::windows::fs::OpenOptionsExt};

use backend_core::operations::{conflicts::Answer, journal};

use super::{
    test_place::{Place, all},
    *,
};

const UNDO: Task = Task::Undo(None);
const REDO: Task = Task::Redo(None);

fn delete(path: PathBuf) -> Task {
    Task::Delete { items: vec![path], forever: false, ask: false }
}

fn move_to(from: &Path, to: PathBuf) -> Task {
    Task::Move { items: vec![from.into()], to }
}

#[test]
fn every_kind_of_work_goes_back_and_forth_also_after_a_restart() {
    let mut place = Place::with_bin();
    let (one, two) = (place.file("a/one.txt", "one"), place.file("a/two.txt", "two"));
    let tree = place.file("a/tree/deep.txt", "deep").parent().unwrap().to_path_buf();
    place.folder("b");
    let mut states = vec![(place.tree("a"), place.tree("b"))];
    let work = [
        Task::Copy { items: vec![one.clone(), tree], to: place.path("b") },
        move_to(&two, place.path("b")),
        Task::Rename { item: one, name: "ONE.txt".into() },
        Task::New { inside: place.path("a"), name: "New".into(), kind: ItemKind::Folder },
        Task::Nest { folder: place.path("a/New"), names: vec!["x".into(), "y".into(), "z".into()] },
        delete(place.path("b/tree")),
    ];
    for task in work.clone() {
        let ran = place.run(task);
        assert_eq!((ran.summary.failed, ran.summary.problem), (0, None));
        states.push((place.tree("a"), place.tree("b")));
    }
    for round in 0..2 {
        for at in (0..work.len()).rev() {
            let ran = place.run(UNDO);
            assert_eq!((ran.summary.failed, ran.summary.problem), (0, None), "undo {at}");
            assert_eq!((place.tree("a"), place.tree("b")), states[at], "round {round} undo {at}");
        }
        assert_eq!(next_undo(&place.history().entries), None);
        assert_eq!(place.run(UNDO).summary, Summary::default());
        place.restart();
        for (at, state) in states.iter().enumerate().skip(1) {
            let ran = place.run(REDO);
            assert_eq!((ran.summary.failed, ran.summary.problem), (0, None), "redo {at}");
            assert_eq!((place.tree("a"), place.tree("b")), *state, "round {round} redo {at}");
        }
        assert_eq!(next_redo(&place.history().entries), None);
        place.restart();
    }
    assert_eq!(place.history().entries.len(), work.len());
}

#[test]
fn folders_inside_each_other_go_back_and_come_again() {
    let mut place = Place::new();
    place.folder("a/New");
    let names = ["x", "y", "z"].map(String::from).to_vec();
    let made = ["x/", "x/y/", "x/y/z/"];
    assert_eq!(place.run(Task::Nest { folder: place.path("a/New"), names }).summary.failed, 0);
    assert_eq!(place.tree("a"), made);
    for _ in 0..2 {
        place.restart();
        let ran = place.run(UNDO);
        assert_eq!((ran.summary.failed, ran.summary.problem), (0, None));
        assert_eq!(place.tree("a"), ["New/"]);
        let ran = place.run(REDO);
        assert_eq!((ran.summary.failed, ran.summary.problem), (0, None));
        assert_eq!(place.tree("a"), made);
    }
}

#[test]
fn undo_brings_back_replaced_files_and_merged_folders() {
    for moving in [false, true] {
        let place = Place::with_bin();
        place.file("from/tree/a.txt", "new a");
        place.file("from/tree/deep/b.txt", "new b");
        place.file("from/tree/deep/c.txt", "c");
        place.file("to/tree/a.txt", "a");
        place.file("to/tree/deep/b.txt", "b");
        let before = (place.tree("from"), place.tree("to"));
        let (items, to) = (vec![place.path("from/tree")], place.path("to"));
        let task = if moving { Task::Move { items, to } } else { Task::Copy { items, to } };
        let ran = place.run_with(task, all(Answer::Replace));
        assert!(matches!(ran.questions[..], [Question::Conflict { for_good: false, .. }]));
        assert_eq!(ran.summary.failed, 0);
        assert_eq!(place.path("from/tree").exists(), !moving);
        let after = (place.tree("from"), place.tree("to"));
        assert_eq!(after.1, ["tree/", "tree/a.txt=new a", "tree/deep/", "tree/deep/b.txt=new b", "tree/deep/c.txt=c"]);
        for _ in 0..2 {
            assert_eq!(place.run(UNDO).summary.failed, 0);
            assert_eq!((place.tree("from"), place.tree("to")), before);
            assert_eq!(place.run(REDO).summary.failed, 0);
            assert_eq!((place.tree("from"), place.tree("to")), after);
        }
    }
}

#[test]
fn undo_asks_before_it_removes_newer_work() {
    let place = Place::with_bin();
    let file = place.file("a.txt", "a");
    place.run(Task::Copy { items: vec![file], to: place.folder("to") });
    place.file("to/a.txt", "hours of work");
    let changed =
        |question: &Question| matches!(question, Question::Undo { problem: UndoProblem::Changed, count: 1, .. });
    let ran = place.run_with(UNDO, |question| {
        assert!(changed(question));
        Reply::No
    });
    assert_eq!((ran.summary.skipped, ran.summary.done), (1, 0));
    assert_eq!(place.read("to/a.txt"), "hours of work");
    // It can be asked again, and even then the newer file only goes to the Recycle Bin.
    assert_eq!(place.run_with(UNDO, |_| Reply::Yes).summary.done, 1);
    assert!(!place.path("to/a.txt").exists());
    assert_eq!(place.run(REDO).summary.done, 1);
    assert_eq!(place.read("to/a.txt"), "hours of work");
}

#[test]
fn undo_offers_to_make_a_missing_folder_again() {
    let place = Place::new();
    let file = place.file("old/a.txt", "a");
    place.run(move_to(&file, place.folder("to")));
    fs::remove_dir(place.path("old")).unwrap();
    let ran = place.run_with(UNDO, |_| Reply::No);
    let expected = Question::Undo { problem: UndoProblem::FolderMissing, count: 1, example: place.path("old") };
    assert_eq!(ran.questions, [expected]);
    assert_eq!(place.read("to/a.txt"), "a");
    assert_eq!(place.run_with(UNDO, |_| Reply::Yes).summary.done, 1);
    assert_eq!(place.read("old/a.txt"), "a");
}

#[test]
fn undo_to_a_taken_name_asks_and_each_answer_can_be_redone() {
    for (answer, back) in [
        (Answer::KeepBoth, vec!["a (2).txt=a", "a.txt=someone else"]),
        (Answer::Replace, vec!["a.txt=a"]),
        (Answer::Skip, vec!["a.txt=someone else"]),
    ] {
        let place = Place::with_bin();
        let file = place.file("old/a.txt", "a");
        place.run(move_to(&file, place.folder("to")));
        place.file("old/a.txt", "someone else");
        let ran = place.run_with(UNDO, all(answer));
        assert_eq!(ran.questions.len(), 1);
        assert_eq!(place.tree("old"), back, "{answer:?}");
        if answer == Answer::Skip {
            assert_eq!(place.read("to/a.txt"), "a");
            assert!(place.history().entries[0].can_undo);
        } else {
            assert_eq!(ran.summary.done, 1);
            assert_eq!(place.run(REDO).summary.done, 1);
            assert_eq!(place.tree("to"), ["a.txt=a"]);
        }
    }
}

#[test]
fn undo_joins_a_folder_with_what_was_left_or_made_there() {
    let place = Place::with_bin();
    place.file("old/tree/a.txt", "a");
    place.file("old/tree/b.txt", "b");
    place.run(move_to(&place.path("old/tree"), place.folder("to")));
    place.file("old/tree/a.txt", "made since");
    let ran = place.run_with(UNDO, all(Answer::KeepBoth));
    assert_eq!((ran.summary.done, ran.summary.failed), (1, 0));
    assert_eq!(place.tree("old/tree"), ["a (2).txt=a", "a.txt=made since", "b.txt=b"]);
    assert!(place.tree("to").is_empty());
    let entries = place.history().entries;
    assert!(entries.len() == 1 && entries[0].can_redo && !entries[0].can_undo);
    // Skipping keeps the rest where it is, and undo can be asked again.
    assert_eq!(place.run(REDO).summary.done, 1);
    place.file("old/tree/a.txt", "again");
    place.run_with(UNDO, all(Answer::Skip));
    assert_eq!(place.tree("to"), ["tree/", "tree/a.txt=made since"]);
    assert!(place.history().entries[0].can_undo);
}

#[test]
fn an_item_that_is_gone_is_told_once_and_undo_goes_on_to_the_next_entry() {
    let place = Place::new();
    let (one, two) = (place.file("a/one.txt", "one"), place.file("a/two.txt", "two"));
    place.run(move_to(&one, place.folder("to")));
    place.run(move_to(&two, place.path("to")));
    fs::remove_file(place.path("to/two.txt")).unwrap();
    let ran = place.run(UNDO);
    assert_eq!((ran.failures[0].code, &ran.failures[0].path), ("missing", &place.path("to/two.txt")));
    assert_eq!(place.run(UNDO).summary.done, 1);
    assert_eq!(place.tree("a"), ["one.txt=one"]);
}

/// The test's own items in the Recycle Bin.
fn in_bin(place: &Place) -> Vec<ItemPath> {
    let mut found = Vec::new();
    backend_system::operations::list_recycle_bin(&|| false, &mut |batch| {
        found.extend(batch.into_iter().filter(|item| item.original.starts_with(&place.root)).map(|item| item.in_bin));
    })
    .unwrap();
    found
}

#[test]
fn restoring_to_a_taken_name_uses_the_conflict_question() {
    let place = Place::with_bin();
    let file = place.file("a.txt", "deleted");
    place.run(delete(file.clone()));
    let deleted = in_bin(&place);
    place.file("a.txt", "newer");
    let ran = place.run_with(Task::Restore(deleted), all(Answer::Replace));
    assert_eq!((ran.questions.len(), ran.summary.done, ran.summary.failed), (1, 1, 0));
    assert_eq!(place.read("a.txt"), "deleted");
    assert_eq!(place.run(UNDO).summary.failed, 0);
    assert_eq!(place.read("a.txt"), "newer");
    assert_eq!(place.run(Task::Restore(vec![place.path("never")])).failures[0].code, "not_found");

    // The user turned the bin off meanwhile: replacing is for good then, but it still works.
    let mut place = Place::with_bin();
    place.run(delete(place.file("a.txt", "deleted")));
    place.file("a.txt", "newer");
    place.operations.has_bin = |_| false;
    let ran = place.run_with(Task::Restore(in_bin(&place)), all(Answer::Replace));
    assert!(matches!(ran.questions[..], [Question::Conflict { for_good: true, .. }]));
    assert_eq!((ran.summary.done, place.read("a.txt")), (1, "deleted".into()));
}

/// Copies `a.txt` over another one. With a Recycle Bin that takes three steps.
fn replaced(place: &Place) -> PathBuf {
    let file = place.file("from/a.txt", "new one");
    place.file("to/a.txt", "old");
    let ran = place.run_with(Task::Copy { items: vec![file], to: place.path("to") }, all(Answer::Replace));
    assert_eq!((ran.summary.done, ran.summary.failed), (1, 0));
    place.path("to/a.txt")
}

#[test]
fn undoing_a_replace_waits_for_a_busy_file_and_then_does_all_of_it() {
    let place = Place::with_bin();
    let file = replaced(&place);
    let busy = fs::File::options().read(true).share_mode(1).open(&file).unwrap();
    let ran = place.run(UNDO);
    assert_eq!((ran.failures.len(), ran.summary.done), (1, 0));
    assert_eq!(place.tree("to"), ["a.txt=new one"]);
    drop(busy);
    assert_eq!(place.run(UNDO).summary.failed, 0);
    assert_eq!(place.tree("to"), ["a.txt=old"]);
}

#[test]
fn redoing_a_replace_keeps_the_old_file_when_the_new_one_is_gone() {
    let place = Place::with_bin();
    replaced(&place);
    place.run(UNDO);
    assert_eq!(place.tree("to"), ["a.txt=old"]);
    let new = place.operations.store(|store| {
        let plan = journal::redo_plan(store, journal::history(store, 1)?[0].id)?;
        Ok(plan.steps[0].step.source().unwrap().to_owned())
    });
    // As if the user had emptied the bin.
    let new = new.unwrap();
    assert!(new.to_str().unwrap().contains("$R") && fs::read_to_string(&new).unwrap() == "new one");
    fs::remove_file(new).unwrap();
    let ran = place.run(REDO);
    assert_eq!((ran.failures.len(), ran.failures[0].code), (1, "missing"));
    assert_eq!(place.tree("to"), ["a.txt=old"]);
}

#[test]
fn undo_says_which_entry_it_worked_on() {
    let place = Place::new();
    place.run(Task::Rename { item: place.file("a.txt", "a"), name: "b.txt".into() });
    let id = place.history().entries[0].id;
    assert_eq!(place.run(UNDO).summary.reversed, Some(id));
    assert_eq!(place.run(REDO).summary.reversed, Some(id));
}

#[test]
fn redo_takes_what_was_undone_last() {
    let place = Place::new();
    let (first, second) = (place.file("first.txt", "1"), place.file("second.txt", "2"));
    let rename = |item: &Path, name: &str| Task::Rename { item: item.into(), name: name.into() };
    place.run(rename(&first, "first new.txt"));
    place.run(rename(&second, "second new.txt"));
    let there = |name: &str| place.path(name).exists();
    place.run(Task::Undo(None));
    place.run(Task::Undo(None));
    assert!(first.exists() && second.exists());
    place.run(Task::Redo(None));
    assert!(there("first new.txt") && second.exists());
    // Between the two, the same work can go back once more.
    place.run(Task::Undo(None));
    assert!(first.exists());
    place.run(Task::Redo(None));
    place.run(Task::Redo(None));
    assert!(there("first new.txt") && there("second new.txt"));
}
