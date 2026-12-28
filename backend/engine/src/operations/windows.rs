//! Hands steps to Windows' copy engine and hears how each one ended.

use std::path::Path;

use backend_core::{
    items::{ItemKind, ItemPath},
    operations::{Step, undo::was_done},
};
use backend_system::operations::{
    self as system, Copied, Inside, OperationError, Outcome, Restore, Signals, Transfer, Work,
};

use super::{Failure, look, remote::is_on_server, seen::Seen, work::Worker};
use crate::remote::places::is_about_server;

impl Worker<'_> {
    /// Lets Windows do `steps`, in order. Returns how each one ended.
    ///
    /// With `finish`, stopping the job does not count: these quick steps complete something that is half done.
    pub fn perform(&self, steps: &[Step], finish: bool, heard: &mut dyn FnMut()) -> Vec<Outcome> {
        let mut outcomes = Vec::with_capacity(steps.len());
        let kind = |step: &Step| (std::mem::discriminant(step), is_on_server(step), self.leaves(step));
        for group in steps.chunk_by(|one, next| kind(one) == kind(next)) {
            outcomes.extend(if is_on_server(&group[0]) {
                self.perform_remote(group, finish, heard)
            } else {
                self.perform_group(group, finish, heard)
            });
        }
        outcomes
    }

    /// Whether this moves to another drive, when that needs more care than Windows' engine takes.
    fn leaves(&self, step: &Step) -> bool {
        match step {
            Step::Move { from, to, replace } if self.care.verify || self.care.exact => {
                let (from, to) = (from.clone(), to.clone());
                system::is_between_drives(&Transfer { from, to, replace: *replace })
            }
            _ => false,
        }
    }

    fn perform_group(&self, steps: &[Step], finish: bool, heard: &mut dyn FnMut()) -> Vec<Outcome> {
        let one_by_one = |path: Result<ItemPath, OperationError>| match path {
            Ok(path) => Outcome { now_at: Some(path), failed: None },
            Err(reason) => Outcome { now_at: None, failed: Some(reason) },
        };
        let hold = self.hold(finish);
        let (stopped, paused, rest) = (|| hold.stopped(), || hold.paused(), || hold.rest());
        let signals = Signals { stopped: &stopped, paused: &paused, rest: &rest };
        // A name can only change by its capital letters this way, and it is the user's own rename.
        if let [Step::Rename { from, to }] = steps {
            return vec![one_by_one(system::rename(from, to.file_name().unwrap_or_default()))];
        }
        if let Step::Edit { .. } = steps[0] {
            return self.edit_group(steps, &hold, heard);
        }
        if let Step::New { .. } = steps[0] {
            let make = |step: &Step| match step {
                Step::New { path, kind } => one_by_one(system::create(path, *kind)),
                _ => one_by_one(Err(OperationError::Failed)),
            };
            return steps.iter().map(make).collect();
        }

        if let Step::Link { .. } = steps[0] {
            let make = |step: &Step| match step {
                Step::Link { .. } if stopped() => one_by_one(Err(OperationError::Cancelled)),
                Step::Link { from, to, kind } => one_by_one(system::link(from, to, *kind)),
                _ => one_by_one(Err(OperationError::Failed)),
            };
            return steps.iter().map(make).collect();
        }

        let mut last = system::Progress::default();
        let mut report = |progress: system::Progress| {
            progress.failures.iter().for_each(|(_, reason)| self.talk.halt_on(*reason));
            // Unpacking has told how far it is. Moving the files to their place takes no time.
            if !matches!(steps[0], Step::Unpack { .. }) {
                self.talk.progress(&progress);
                last = progress;
            }
            heard();
        };
        let transfers = || -> Vec<Transfer> {
            let transfer = |step: &Step| match step {
                Step::Copy { from, to, replace } | Step::Move { from, to, replace } => {
                    Some(Transfer { from: from.clone(), to: to.clone(), replace: *replace })
                }
                Step::Rename { from, to } | Step::Unpack { from, to } => {
                    Some(Transfer { from: from.clone(), to: to.clone(), replace: false })
                }
                _ => None,
            };
            steps.iter().filter_map(transfer).collect()
        };
        let paths = || -> Vec<ItemPath> { steps.iter().filter_map(Step::source).map(Path::to_owned).collect() };
        let result = match &steps[0] {
            Step::Copy { .. } => system::run_with(Work::Copy(&transfers()), self.care, signals, &mut report),
            Step::Move { .. } | Step::Rename { .. } | Step::Unpack { .. } => {
                system::run_with(Work::Move(&transfers()), self.care, signals, &mut report)
            }
            Step::Recycle { .. } => system::run_with(Work::Recycle(&paths()), self.care, signals, &mut report),
            Step::Delete { .. } | Step::New { .. } | Step::Link { .. } | Step::Edit { .. } => {
                system::run_with(Work::Delete(&paths()), self.care, signals, &mut report)
            }
            Step::Restore { .. } => {
                let item = |step: &Step| match step {
                    Step::Restore { bin, to } => Some(Restore { in_bin: bin.clone(), to: to.clone() }),
                    _ => None,
                };
                let items: Vec<_> = steps.iter().filter_map(item).collect();
                system::restore(&items, signals, &mut report).map(|outcomes| Copied { outcomes, inside: Vec::new() })
            }
        };
        self.talk.batch_ended(&last);
        match result {
            Ok(done) => {
                for Inside { index, from, to, reason } in done.inside {
                    let folder = steps[index].source().unwrap_or(Path::new("")).to_owned();
                    let failure = Failure { path: from, to: Some(to), code: reason.code() };
                    self.inside.borrow_mut().entry(folder).or_default().push(failure);
                }
                done.outcomes
            }
            Err(reason) => {
                self.talk.halt_on(reason);
                vec![Outcome { now_at: None, failed: Some(reason) }; steps.len()]
            }
        }
    }
}

/// Some failures still changed the disk, such as a folder with one busy file. Then undo must know about it.
pub fn happened_anyway(step: &Step, outcome: &Outcome, reason: OperationError) -> bool {
    if outcome.now_at.is_some() {
        return true;
    }
    // Whatever has the name now is not ours. A server that is lost cannot be asked.
    if reason == OperationError::AlreadyExists || is_about_server(reason) {
        return false;
    }
    let there = |path: Option<&Path>| path.and_then(|path| look::look(path).ok()?);
    if let Step::Copy { .. } = step {
        // The name was free before, so a folder there now is the part that was done.
        return there(step.target()).is_some_and(|now| now.kind == ItemKind::Folder);
    }
    let half_moved = matches!(step, Step::Move { replace: false, .. } | Step::Unpack { .. })
        && there(step.target()).is_some_and(|now| now.kind == ItemKind::Folder);
    half_moved
        || step.source().is_some_and(look::is_gone)
            && look::facts(step, &mut Seen::default()).is_ok_and(|now| was_done(step, &now))
}

/// `step` with the name the item really got, when that is not the planned one.
pub fn landed_elsewhere(step: &Step, now_at: Option<&Path>) -> Option<Step> {
    let (name, planned) = (now_at?.file_name()?, step.target()?.file_name()?);
    if name.to_string_lossy().to_lowercase() == planned.to_string_lossy().to_lowercase() {
        return None;
    }
    let mut step = step.clone();
    if let Step::Copy { to, .. }
    | Step::Move { to, .. }
    | Step::Rename { to, .. }
    | Step::Link { to, .. }
    | Step::Restore { to, .. }
    | Step::Unpack { to, .. }
    | Step::New { path: to, .. } = &mut step
    {
        to.set_file_name(name);
    }
    Some(step)
}
