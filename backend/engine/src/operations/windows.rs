//! Hands steps to Windows' copy engine and hears how each one ended.

use std::path::Path;

use backend_core::{
    items::{ItemKind, ItemPath},
    operations::{Step, undo::was_done},
};
use backend_system::operations::{self as system, OperationError, Outcome, Restore, Transfer, Work};

use super::{look, remote::is_on_server, seen::Seen, work::Worker};
use crate::remote::places::is_about_server;

impl Worker<'_> {
    /// Lets Windows do `steps`, in order. Returns how each one ended.
    ///
    /// With `finish`, stopping the job does not count: these quick steps complete something that is half done.
    pub fn perform(&self, steps: &[Step], finish: bool, heard: &mut dyn FnMut()) -> Vec<Outcome> {
        let mut outcomes = Vec::with_capacity(steps.len());
        let kind = |step: &Step| (std::mem::discriminant(step), is_on_server(step));
        for group in steps.chunk_by(|one, next| kind(one) == kind(next)) {
            outcomes.extend(if is_on_server(&group[0]) {
                self.perform_remote(group, finish, heard)
            } else {
                self.perform_group(group, finish, heard)
            });
        }
        outcomes
    }

    fn perform_group(&self, steps: &[Step], finish: bool, heard: &mut dyn FnMut()) -> Vec<Outcome> {
        let one_by_one = |path: Result<ItemPath, OperationError>| match path {
            Ok(path) => Outcome { now_at: Some(path), failed: None },
            Err(reason) => Outcome { now_at: None, failed: Some(reason) },
        };
        // On a full disk these steps still work.
        let is_gone = || self.talk.halted() == Some(OperationError::DriveGone.code());
        let stopped = || if finish { is_gone() } else { self.talk.stopped() };
        // A name can only change by its capital letters this way, and it is the user's own rename.
        if let [Step::Rename { from, to }] = steps {
            return vec![one_by_one(system::rename(from, to.file_name().unwrap_or_default()))];
        }
        if let Step::Edit { .. } = steps[0] {
            return self.edit_group(steps, &stopped, heard);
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
            Step::Copy { .. } => system::run(Work::Copy(&transfers()), &stopped, &mut report),
            Step::Move { .. } | Step::Rename { .. } | Step::Unpack { .. } => {
                system::run(Work::Move(&transfers()), &stopped, &mut report)
            }
            Step::Recycle { .. } => system::run(Work::Recycle(&paths()), &stopped, &mut report),
            Step::Delete { .. } | Step::New { .. } | Step::Edit { .. } => {
                system::run(Work::Delete(&paths()), &stopped, &mut report)
            }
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
    | Step::Restore { to, .. }
    | Step::Unpack { to, .. }
    | Step::New { path: to, .. } = &mut step
    {
        to.set_file_name(name);
    }
    Some(step)
}
