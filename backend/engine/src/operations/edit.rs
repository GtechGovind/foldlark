//! Changes what is known about files: attributes, details inside them, shortcuts and more.

use std::path::Path;

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    operations::{
        Step,
        edits::{Edit, Field},
        journal::OperationKind,
    },
};
use backend_system::operations::{self as system, OperationError, Outcome};

use super::{
    look,
    rest::Hold,
    work::{Unit, Worker},
};

/// The window hears of progress after this many files.
const TELL_EVERY: usize = 16;

impl Worker<'_> {
    pub fn edit(&mut self, items: Vec<ItemPath>, changes: &[(Field, Option<String>)], inside: bool) {
        let job = Job::start(events::PROPERTIES_SAVE);
        let mut all = Vec::new();
        for item in look::without_nested(items) {
            if inside {
                self.with_everything_inside(item, &mut all);
            } else {
                all.push(item);
            }
        }
        let mut units = Vec::new();
        for path in all {
            if self.talk.stopped() {
                break;
            }
            match edits(&path, changes) {
                Ok(edits) if edits.is_empty() => {}
                Ok(edits) => {
                    units.push(Unit { from: path.clone(), to: None, steps: vec![Step::Edit { path, edits }] });
                }
                Err(reason) => self.fail(&path, None, reason.code()),
            }
        }
        if !units.is_empty() && !self.talk.stopped() && self.begin(OperationKind::Edit) {
            self.run_units(&units, &mut || {});
        }
        match self.summary.problem.or(self.talk.halted()) {
            Some(code) => job.failed(code),
            None if self.talk.cancelled() => job.failed(OperationError::Cancelled.code()),
            None if self.summary.failed > 0 => job.failed("some_failed"),
            None => job.done(Some(self.summary.done as u64)),
        }
    }

    /// Adds `item` and all it holds. Links are not followed: what they lead to is somewhere else.
    fn with_everything_inside(&mut self, item: ItemPath, all: &mut Vec<ItemPath>) {
        let mut waiting = vec![item];
        while let Some(path) = waiting.pop() {
            if self.talk.stopped() {
                return;
            }
            let is_folder = matches!(look::look(&path), Ok(Some(found)) if found.kind == ItemKind::Folder);
            if is_folder {
                match look::children(&path) {
                    Ok(names) => waiting.extend(names.into_iter().map(|name| path.join(name))),
                    Err(reason) => self.fail(&path, None, reason.code()),
                }
            }
            all.push(path);
        }
    }

    pub fn edit_group(&self, steps: &[Step], hold: &Hold, heard: &mut dyn FnMut()) -> Vec<Outcome> {
        let mut now = system::Progress { items_total: steps.len() as u64, ..Default::default() };
        let mut outcomes = Vec::with_capacity(steps.len());
        for (number, step) in steps.iter().enumerate() {
            let done = match step {
                _ if !hold.may_go_on() => Err(OperationError::Cancelled),
                Step::Edit { path, edits } => system::apply_edits(path, edits),
                _ => Err(OperationError::Failed),
            };
            if let Err(reason) = done {
                self.talk.halt_on(reason);
            }
            outcomes.push(Outcome { now_at: None, failed: done.err() });
            now.items_done = number as u64 + 1;
            if number % TELL_EVERY == 0 {
                self.talk.progress(&now);
                heard();
            }
        }
        self.talk.batch_ended(&now);
        outcomes
    }
}

/// Only what is really different, with the value it has now.
fn edits(path: &Path, changes: &[(Field, Option<String>)]) -> Result<Vec<Edit>, OperationError> {
    let is_folder = look::look(path)?.ok_or(OperationError::NotFound)?.kind == ItemKind::Folder;
    let mut edits = Vec::new();
    for (field, after) in changes {
        // On a folder this mark means something else: that it has its own icon.
        if is_folder && *field == Field::ReadOnly {
            continue;
        }
        let before = system::read_field(path, field)?;
        if !field.is_same(before.as_deref(), after.as_deref()) {
            edits.push(Edit { field: field.clone(), before, after: after.clone() });
        }
    }
    Ok(edits)
}

/// Whether a value is no longer the one that `step` wants to change.
pub fn is_edited_again(step: &Step) -> bool {
    let Step::Edit { path, edits } = step else { return false };
    let is_other = |edit: &Edit| {
        system::read_field(path, &edit.field)
            .is_ok_and(|now| !edit.field.is_same(now.as_deref(), edit.before.as_deref()))
    };
    edits.iter().any(is_other)
}
