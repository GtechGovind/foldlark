use std::path::PathBuf;

use super::super::{
    Step,
    journal::{Direction, OperationKind, begin, history, plan, plan_reverse, undo_plan},
};
use super::*;

fn rename(from: &str, to: &str) -> Step {
    Step::Rename { from: PathBuf::from(from), to: PathBuf::from(to) }
}

#[test]
fn a_step_that_was_turned_around_leaves_no_trace() {
    let store = Store::in_memory().unwrap();
    let operation = begin(&store, OperationKind::Rename).unwrap();
    let ids = plan(&store, operation, &[rename("a", "b"), rename("c", "d")]).unwrap();
    mark_renamed(&store, &ids).unwrap();
    unmark(&store, ids[1]).unwrap();
    let undo = undo_plan(&store, operation).unwrap();
    assert_eq!(undo.steps.iter().map(|step| step.step.clone()).collect::<Vec<_>>(), [rename("b", "a")]);

    // An undo that is turned around can be undone again.
    let back = plan_reverse(&store, operation, Direction::Undo, &undo.steps).unwrap();
    mark_renamed(&store, &back).unwrap();
    assert!(!history(&store, 1).unwrap()[0].can_undo);
    unmark(&store, back[0]).unwrap();
    assert_eq!(undo_plan(&store, operation).unwrap(), undo);
}

#[test]
fn tags_go_with_a_renamed_item_and_back_when_it_was_turned_around() {
    let store = Store::in_memory().unwrap();
    let [a, b] = [r"C:\a", r"C:\b"].map(PathBuf::from);
    store.save_note(&(a.clone(), crate::items::ItemKind::File, None), "hello").unwrap();
    let has_note = |path: &PathBuf| store.organised().unwrap().of(path).is_some();
    let operation = begin(&store, OperationKind::Rename).unwrap();
    let ids = plan(&store, operation, &[rename(r"C:\a", r"C:\b")]).unwrap();
    mark_renamed(&store, &ids).unwrap();
    assert!(has_note(&b) && !has_note(&a));
    unmark(&store, ids[0]).unwrap();
    assert!(has_note(&a) && !has_note(&b));
}
