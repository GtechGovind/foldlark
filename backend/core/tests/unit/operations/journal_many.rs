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
