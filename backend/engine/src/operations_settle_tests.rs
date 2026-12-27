//! What the next start finds after the app was killed in the middle of a step.

use backend_core::operations::{
    Step,
    journal::{self, OperationKind},
};

use super::{test_place::Place, *};

const UNDO: Task = Task::Undo(None);

/// Saves steps as if the app was killed before it could mark them.
fn cut_off(place: &Place, steps: &[Step]) {
    let saved = place.operations.store(|store| {
        let operation = journal::begin(store, OperationKind::Move)?;
        journal::plan(store, operation, steps)
    });
    saved.unwrap();
}

#[test]
fn steps_cut_off_by_a_crash_are_looked_at_before_anything_else() {
    let mut place = Place::new();
    // Moved, but never marked.
    place.file("to/moved.txt", "moved");
    cut_off(&place, &[Step::Move { from: place.path("moved.txt"), to: place.path("to/moved.txt"), replace: false }]);
    // Only half copied.
    place.file("whole.txt", "all of it");
    place.file("to/half.txt", "all");
    cut_off(&place, &[Step::Copy { from: place.path("whole.txt"), to: place.path("to/half.txt"), replace: false }]);
    place.restart();
    let history = place.history();
    assert_eq!((history.entries.len(), history.unfinished), (1, 1));
    assert_eq!(place.history().unfinished, 0);
    assert_eq!(place.run(UNDO).summary.done, 1);
    assert_eq!(place.read("moved.txt"), "moved");
    assert_eq!(place.tree("to"), ["half.txt=all"]);
}

#[test]
fn a_cut_off_replace_keeps_the_only_copy_where_the_user_finds_it() {
    let mut place = Place::new();
    place.file("to/a.txt", "old");
    place.file("to/~12-0.tmp", "the only copy");
    cut_off(&place, &[Step::Move { from: place.path("a.txt"), to: place.path("to/a.txt"), replace: true }]);
    place.restart();
    place.history();
    assert_eq!(place.tree("to"), ["a (2).txt=the only copy", "a.txt=old"]);
}

#[test]
fn a_cut_off_delete_can_still_be_undone() {
    let mut place = Place::with_bin();
    let file = place.file("a.txt", "a");
    place.run(Task::Delete { items: vec![file.clone()], forever: false });
    let bin = place.operations.store(|store| {
        let plan = journal::undo_plan(store, journal::history(store, 1)?[0].id)?;
        Ok(plan.steps[0].step.source().unwrap().to_owned())
    });
    assert!(bin.unwrap().exists());
    cut_off(&place, &[Step::Recycle { path: file }]);
    place.restart();
    let entries = place.history().entries;
    assert!(entries[0].can_undo);
    assert_eq!(place.run(UNDO).summary.done, 1);
    assert_eq!(place.read("a.txt"), "a");
}

#[test]
fn undoing_a_cut_off_change_of_capitals_ends() {
    let mut place = Place::new();
    let folder = place.folder("a/tree");
    cut_off(&place, &[Step::Rename { from: folder.clone(), to: place.path("a/TREE") }]);
    place.restart();
    assert_eq!(place.run(UNDO).summary.failed, 0);
    assert!(folder.exists());
}

#[test]
fn a_replace_cut_off_before_it_began_leaves_nothing_to_undo() {
    let mut place = Place::new();
    let (from, to, free) = (place.file("a.txt", "new one"), place.file("to/a.txt", "old"), place.path("to/a (2).txt"));
    let steps = [
        Step::Copy { from, to: free.clone(), replace: false },
        Step::Recycle { path: to.clone() },
        Step::Rename { from: free, to },
    ];
    cut_off(&place, &steps);
    place.restart();
    let history = place.history();
    assert_eq!((history.entries.len(), history.unfinished), (0, 1));
    place.run(UNDO);
    assert_eq!(place.tree("to"), ["a.txt=old"]);
}
