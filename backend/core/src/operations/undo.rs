//! Turns finished steps around, and checks that doing so loses nothing.

use super::{Stamp, Step, edits::Edit, journal::StepId, paths};
use crate::items::ItemPath;

/// One step of an undo or redo, ready to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReverseStep {
    /// The first step of this chain of undo and redo.
    pub(super) origin: StepId,
    pub step: Step,
    /// How the item looked when we last touched it. `None` when that is not known.
    pub made: Option<Stamp>,
}

/// What undo or redo would do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub steps: Vec<ReverseStep>,
    /// Steps that stay as they are, because they were for good.
    pub cannot: usize,
}

/// How things are on the disk right now, read just before a step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Facts {
    /// The item at the step's source, if it exists.
    pub source: Option<Stamp>,
    /// The item at the step's target, if it exists.
    pub target: Option<Stamp>,
    /// The folder that will hold the target exists.
    pub target_folder: bool,
}

/// Why an undo or redo step needs a question first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoProblem {
    /// The item is gone, so this step cannot run.
    Missing,
    /// The item was changed since, or may have been. The step would remove newer work.
    Changed,
    /// Something else is there now. Use the conflict questions.
    NameTaken,
    /// The old folder no longer exists. Offer to make it again.
    FolderMissing,
}

impl UndoProblem {
    /// A short fixed reason, for logs and for the frontend to turn into words.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Changed => "changed",
            Self::NameTaken => "name_taken",
            Self::FolderMissing => "folder_missing",
        }
    }
}

/// The step that takes `step` back, or `None` when it was for good. `bin` is where a recycled item lies now.
pub fn reverse(step: Step, bin: Option<ItemPath>) -> Option<Step> {
    if !step.can_undo() {
        return None;
    }
    Some(match step {
        Step::Copy { to, .. } | Step::Restore { to, .. } | Step::Link { to, .. } | Step::Unpack { to, .. } => {
            Step::Recycle { path: to }
        }
        Step::New { path, .. } => Step::Recycle { path },
        Step::Move { from, to, .. } => Step::Move { from: to, to: from, replace: false },
        Step::Rename { from, to } => Step::Rename { from: to, to: from },
        Step::Recycle { path } => Step::Restore { bin: bin?, to: path },
        Step::Edit { path, edits } => Step::Edit { path, edits: edits.into_iter().rev().map(Edit::reversed).collect() },
        Step::Delete { .. } => return None,
    })
}

/// Checks one undo or redo step against the disk. `None` means it is safe to run.
pub fn check(reverse: &ReverseStep, now: &Facts) -> Option<UndoProblem> {
    let Some(source) = now.source else {
        return Some(UndoProblem::Missing);
    };
    // It puts back single values, and leaves everything else in the file as it is now.
    if matches!(reverse.step, Step::Edit { .. }) {
        return None;
    }
    let Some(target) = reverse.step.target() else {
        // Only steps that remove the item can lose newer work. A move takes the changes with it.
        return (reverse.made != Some(source)).then_some(UndoProblem::Changed);
    };
    let only_letter_case = reverse.step.source().is_some_and(|source| paths::is_same(source, target));
    if !now.target_folder {
        Some(UndoProblem::FolderMissing)
    } else if now.target.is_some() && !only_letter_case {
        Some(UndoProblem::NameTaken)
    } else {
        None
    }
}

/// Decides whether a step that was cut off had been done, from what is on the disk after the restart.
///
/// When in doubt the answer is no, so undo never removes a file that may not be ours.
pub fn was_done(step: &Step, now: &Facts) -> bool {
    match (step, now.source, now.target) {
        // A copy keeps its size and date.
        (Step::Copy { .. }, Some(source), Some(target)) => source == target,
        (Step::Move { .. } | Step::Restore { .. } | Step::Unpack { .. }, None, Some(_)) => true,
        (Step::Rename { from, to }, source, Some(_)) => source.is_none() || paths::is_same(from, to),
        // The name was free before, and nobody else makes one like it.
        (Step::Link { .. }, _, Some(_)) => true,
        (Step::New { kind, .. }, _, Some(target)) => target.kind == *kind,
        (Step::Recycle { .. } | Step::Delete { .. }, None, _) => true,
        _ => false,
    }
}
