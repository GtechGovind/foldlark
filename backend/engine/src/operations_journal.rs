//! Where the steps of one operation are saved, and which earlier steps they take back.

use std::collections::HashMap;

use backend_core::{
    items::ItemPath,
    operations::{
        OperationError, Step,
        journal::{self, Direction, OperationId, StepId},
        undo::ReverseStep,
    },
    store::Store,
};

/// Where steps are saved.
pub struct Journal {
    pub operation: OperationId,
    pub reverses: Reverses,
    /// Finished steps of [`Reverses::One`]. They only count together, once all of it is complete.
    pub held: Vec<(StepId, Step)>,
}

/// Which earlier step a new one takes back.
pub enum Reverses {
    /// None: this is new work.
    Nothing,
    /// Each to the undo step with the same source.
    Each(Direction, HashMap<ItemPath, ReverseStep>),
    /// All to one undo step that takes several real steps.
    One(Direction, ReverseStep),
}

impl Journal {
    pub fn new(operation: OperationId, reverses: Reverses) -> Self {
        Self { operation, reverses, held: Vec::new() }
    }

    /// Saves steps before they are done.
    pub fn plan(&self, store: &Store, steps: &[Step]) -> Result<Vec<StepId>, OperationError> {
        let direction = match &self.reverses {
            Reverses::Nothing => return journal::plan(store, self.operation, steps),
            Reverses::Each(direction, _) | Reverses::One(direction, _) => *direction,
        };
        let part = |step: &Step| {
            let mut part = match &self.reverses {
                Reverses::Nothing => None,
                Reverses::Each(_, each) => each.get(step.source()?).cloned(),
                Reverses::One(_, whole) => Some(whole.clone()),
            }?;
            part.step = step.clone();
            Some(part)
        };
        journal::plan_reverse(store, self.operation, direction, &steps.iter().filter_map(part).collect::<Vec<_>>())
    }
}
