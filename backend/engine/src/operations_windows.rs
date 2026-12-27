//! Hands steps to Windows' copy engine and hears how each one ended.

use std::path::Path;

use backend_core::{
    items::{ItemKind, ItemPath},
    operations::{Step, undo::was_done},
};
use backend_system::operations::{self as system, OperationError, Outcome, Restore, Transfer, Work};

use super::{look, work::Worker};

impl Worker<'_> {
    /// Lets Windows do `steps`, in order. Returns how each one ended.
    ///
    /// With `finish`, stopping the job does not count: these quick steps complete something that is half done.
    pub fn perform(&self, steps: &[Step], finish: bool, heard: &mut dyn FnMut()) -> Vec<Outcome> {
        let mut outcomes = Vec::with_capacity(steps.len());
        for group in steps.chunk_by(|one, next| std::mem::discriminant(one) == std::mem::discriminant(next)) {
            let mut group_outcomes = self.perform_group(group, finish, heard);
            // Windows ends a whole delete when the bin refuses one item. The others deserve their try.
            while let Some(rest) = cut_short(&group_outcomes).filter(|_| finish || !self.talk.stopped()) {
                let again: Vec<Step> = rest.iter().map(|at| group[*at].clone()).collect();
                let new = self.perform_group(&again, finish, heard);
                let helped = new.iter().any(|outcome| outcome.failed != Some(OperationError::Cancelled));
                rest.into_iter().zip(new).for_each(|(at, outcome)| group_outcomes[at] = outcome);
                if !helped {
                    break;
                }
            }
            outcomes.extend(group_outcomes);
        }
        outcomes
    }

    fn perform_group(&self, steps: &[Step], finish: bool, heard: &mut dyn FnMut()) -> Vec<Outcome> {
        let one_by_one = |path: Result<ItemPath, OperationError>| match path {
            Ok(path) => Outcome { now_at: Some(path), failed: None },
            Err(reason) => Outcome { now_at: None, failed: Some(reason) },
        };
        let stopped = || if finish { self.talk.halted().is_some() } else { self.talk.stopped() };
        // A name can only change by its capital letters this way, and it is the user's own rename.
        if let [Step::Rename { from, to }] = steps {
            return vec![one_by_one(system::rename(from, to.file_name().unwrap_or_default()))];
        }
        if let Step::New { .. } = steps[0] {
            let make = |step: &Step| match step {
                Step::New { path, kind } => one_by_one(system::create(path, *kind)),
                _ => one_by_one(Err(OperationError::Failed)),
            };
            return steps.iter().map(make).collect();
        }

        let mut last = system::Progress::default();
        let mut report = |progress: system::Progress| {
            progress.failures.iter().for_each(|(_, reason)| self.talk.halt_on(*reason));
            self.talk.progress(&progress);
            last = progress;
            heard();
        };
        let transfers = || -> Vec<Transfer> {
            let transfer = |step: &Step| match step {
                Step::Copy { from, to, replace } | Step::Move { from, to, replace } => {
                    Some(Transfer { from: from.clone(), to: to.clone(), replace: *replace })
                }
                Step::Rename { from, to } => Some(Transfer { from: from.clone(), to: to.clone(), replace: false }),
                _ => None,
            };
            steps.iter().filter_map(transfer).collect()
        };
        let paths = || -> Vec<ItemPath> { steps.iter().filter_map(Step::source).map(Path::to_owned).collect() };
        let result = match &steps[0] {
            Step::Copy { .. } => system::run(Work::Copy(&transfers()), &stopped, &mut report),
            Step::Move { .. } | Step::Rename { .. } => system::run(Work::Move(&transfers()), &stopped, &mut report),
            Step::Recycle { .. } => system::run(Work::Recycle(&paths()), &stopped, &mut report),
            Step::Delete { .. } | Step::New { .. } => system::run(Work::Delete(&paths()), &stopped, &mut report),
            Step::Restore { .. } => {
                let item = |step: &Step| match step {
                    Step::Restore { bin, to } => Some(Restore { in_bin: bin.clone(), to: to.clone() }),
                    _ => None,
                };
                system::restore(&steps.iter().filter_map(item).collect::<Vec<_>>(), &stopped, &mut report)
            }
        };
        self.talk.batch_ended(&last);
        result.unwrap_or_else(|reason| {
            self.talk.halt_on(reason);
            vec![Outcome { now_at: None, failed: Some(reason) }; steps.len()]
        })
    }
}

/// The items Windows never tried although nobody stopped it, when it did try others.
fn cut_short(outcomes: &[Outcome]) -> Option<Vec<usize>> {
    let untried = |outcome: &Outcome| outcome.failed == Some(OperationError::Cancelled) && outcome.now_at.is_none();
    let rest: Vec<usize> = (0..outcomes.len()).filter(|at| untried(&outcomes[*at])).collect();
    (!rest.is_empty() && rest.len() < outcomes.len()).then_some(rest)
}

/// Some failures still changed the disk, such as a folder with one busy file. Then undo must know about it.
pub fn happened_anyway(step: &Step, outcome: &Outcome, reason: OperationError) -> bool {
    if outcome.now_at.is_some() {
        return true;
    }
    // Whatever has the name now is not ours.
    if reason == OperationError::AlreadyExists {
        return false;
    }
    let there = |path: Option<&Path>| path.and_then(|path| look::look(path).ok()?);
    if let Step::Copy { .. } = step {
        // The name was free before, so a folder there now is the part that was done.
        return there(step.target()).is_some_and(|now| now.kind == ItemKind::Folder);
    }
    let half_moved = matches!(step, Step::Move { replace: false, .. })
        && there(step.target()).is_some_and(|now| now.kind == ItemKind::Folder);
    half_moved || step.source().is_some_and(look::is_gone) && look::facts(step).is_ok_and(|now| was_done(step, &now))
}

/// `step` with the name the item really got, when that is not the planned one.
pub fn landed_elsewhere(step: &Step, now_at: Option<&Path>) -> Option<Step> {
    let (name, planned) = (now_at?.file_name()?, step.target()?.file_name()?);
    if name.to_string_lossy().to_lowercase() == planned.to_string_lossy().to_lowercase() {
        return None;
    }
    let mut step = step.clone();
    if let Step::Copy { to, .. } | Step::Move { to, .. } | Step::Rename { to, .. } | Step::Restore { to, .. } =
        &mut step
    {
        to.set_file_name(name);
    }
    Some(step)
}
