//! Marks many simple steps of the undo journal at once.

use super::{
    OperationError, Step,
    journal::{StepId, saved_step},
};
use crate::store::{Store, follow, has_marks};

/// Marks renames as done, all in one go.
pub fn mark_renamed(store: &Store, steps: &[StepId]) -> Result<(), OperationError> {
    Ok(store.write(|change| {
        let mut replaced = change.prepare(
            "UPDATE steps SET state = 2 WHERE state = 1
             AND (operation, origin) = (SELECT operation, origin FROM steps WHERE id = ?1)",
        )?;
        let mut done = change.prepare("UPDATE steps SET state = 1 WHERE id = ?1")?;
        // Looking for the marks of many thousand items takes time that is wasted when nothing has any.
        let has_marks = has_marks(change)?;
        steps.iter().try_for_each(|id| {
            replaced.execute([id.0])?;
            done.execute([id.0])?;
            let step = if has_marks { saved_step(change, *id)? } else { None };
            step.map_or(Ok(()), |step| follow(change, &step))
        })
    })?)
}

/// Forgets a finished step that was turned around right away. The step it had taken the place of counts again.
pub fn unmark(store: &Store, step: StepId) -> Result<(), OperationError> {
    Ok(store.write(|change| {
        change.execute(
            "UPDATE steps SET state = 1 WHERE id = (
                 SELECT max(before.id) FROM steps AS before JOIN steps AS this USING (operation, origin)
                 WHERE this.id = ?1 AND before.id < ?1 AND before.state = 2)",
            [step.0],
        )?;
        if let Some(Step::Rename { from, to }) = saved_step(change, step)? {
            // Tags and notes go back with the item.
            follow(change, &Step::Rename { from: to, to: from })?;
        }
        change.execute("DELETE FROM steps WHERE id = ?1", [step.0]).map(drop)
    })?)
}

#[cfg(test)]
#[path = "../../tests/unit/operations/journal_many.rs"]
mod tests;
