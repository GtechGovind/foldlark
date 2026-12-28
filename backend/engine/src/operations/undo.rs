//! Takes finished operations back, and does them again.

use std::{collections::HashSet, path::Path};

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
    operations::{
        Step,
        journal::{self, Direction, HistoryEntry, OperationId, OperationKind},
        undo::{ReverseStep, UndoProblem, check},
    },
    store::Store,
};
use backend_system::operations::OperationError;

use super::{
    Question, Reply,
    edit::is_edited_again,
    journal::{Journal, Reverses},
    look,
    seen::Seen,
    transfer::{Mode, Transfers},
    work::{Unit, Worker},
};

/// How far back Undo without an entry looks.
const RECENT: usize = 100;

/// What Undo takes back next. `entries` are newest first.
pub fn next_undo(entries: &[HistoryEntry]) -> Option<OperationId> {
    entries.iter().find(|entry| entry.can_undo).map(|entry| entry.id)
}

/// What Redo does again next: the last one undone, unless something newer was done since.
pub fn next_redo(entries: &[HistoryEntry]) -> Option<OperationId> {
    let newest_done = entries.iter().position(|entry| entry.can_undo).map_or(entries.len(), |at| at + 1);
    let undone = entries[..newest_done].iter().filter(|entry| entry.can_redo);
    undone.max_by_key(|entry| entry.undone).map(|entry| entry.id)
}

/// Steps of one kind, sorted by what must happen first.
#[derive(Default)]
struct Sorted {
    ready: Vec<ReverseStep>,
    changed: Vec<ReverseStep>,
    without_folder: Vec<ReverseStep>,
    taken: Vec<ReverseStep>,
    gone: Vec<ReverseStep>,
    failed: Vec<(ReverseStep, OperationError)>,
}

impl Worker<'_> {
    pub fn reverse(&mut self, direction: Direction, id: Option<OperationId>) {
        let job = Job::start(events::UNDO_RUN);
        match self.reverse_steps(direction, id) {
            Err(code) => {
                self.summary.problem = Some(code);
                job.failed(code);
            }
            Ok(()) if self.talk.cancelled() => {}
            Ok(()) => match self.summary.problem.or(self.talk.halted()) {
                Some(code) => job.failed(code),
                None => job.done(Some(self.summary.done as u64)),
            },
        }
    }

    fn reverse_steps(&mut self, direction: Direction, id: Option<OperationId>) -> Result<(), &'static str> {
        let next = |store: &Store| {
            let entries = journal::history(store, RECENT)?;
            Ok(if direction == Direction::Undo { next_undo(&entries) } else { next_redo(&entries) })
        };
        let Some(operation) = id.map_or_else(|| self.store(next), |id| Ok(Some(id)))? else { return Ok(()) };
        let plan = self.store(|store| match direction {
            Direction::Undo => journal::undo_plan(store, operation),
            Direction::Redo => journal::redo_plan(store, operation),
        })?;
        if self.store(|store| journal::kind(store, operation))? == Some(OperationKind::Sync) {
            // Otherwise a file that Undo took away would look deleted by the user, and go on the other side too.
            self.store(|store| Ok(store.forget_synced()?))?;
        }
        self.summary.cannot_undo = plan.cannot;
        self.summary.reversed = Some(operation);
        let mut transfers = Transfers::new(Mode::Move);
        let mut left = plan.steps;
        let mut stuck = HashSet::new();
        let only_renames = left.len() > 1 && left.iter().all(|step| matches!(step.step, Step::Rename { .. }));
        while let Some(first) = left.first().filter(|_| !self.talk.stopped() && self.summary.problem.is_none()) {
            let kind = std::mem::discriminant(&first.step);
            let end = left.iter().position(|step| std::mem::discriminant(&step.step) != kind).unwrap_or(left.len());
            let group: Vec<_> = left.drain(..end).collect();
            let single =
                if only_renames { self.reverse_renames(direction, operation, group.clone()) } else { group.clone() };
            if !single.is_empty() {
                self.reverse_group(direction, operation, single, &mut transfers);
            }
            let not_done = group.iter().filter(|step| is_not_done(direction, &step.step));
            stuck.extend(not_done.flat_map(|step| paths(&step.step)).map(Path::to_owned));
            leave_out(&mut left, &mut stuck);
        }
        Ok(())
    }

    /// Checks steps that do not depend on each other right before they run, and asks what must be asked.
    fn reverse_group(
        &mut self,
        direction: Direction,
        operation: OperationId,
        mut steps: Vec<ReverseStep>,
        transfers: &mut Transfers,
    ) {
        let (mut folders_made, mut changed_is_fine) = (false, false);
        let sorted = loop {
            if self.talk.stopped() {
                return;
            }
            let mut sorted = sort(&steps, changed_is_fine, folders_made);
            // After an answer everything is looked at again: the user may have taken a while.
            let (problem, asked) = if !sorted.without_folder.is_empty() && !folders_made {
                (UndoProblem::FolderMissing, std::mem::take(&mut sorted.without_folder))
            } else if !sorted.changed.is_empty() {
                (UndoProblem::Changed, std::mem::take(&mut sorted.changed))
            } else {
                break sorted;
            };
            let example = match problem {
                UndoProblem::FolderMissing => asked[0].step.target().and_then(Path::parent),
                _ => asked[0].step.source(),
            };
            let example = example.unwrap_or(Path::new("")).to_owned();
            match self.ask(Question::Undo { problem, count: asked.len(), example }) {
                None => return,
                Some(Reply::Yes) if problem == UndoProblem::Changed => changed_is_fine = true,
                Some(Reply::Yes) => {
                    folders_made = true;
                    for folder in asked.iter().filter_map(|step| step.step.target()?.parent()) {
                        self.make_folders(folder);
                    }
                }
                Some(_) => {
                    self.summary.skipped += asked.len();
                    steps.retain(|step| !asked.contains(step));
                }
            }
        };
        for (step, reason) in &sorted.failed {
            self.fail(step.step.source().unwrap_or(Path::new("")), step.step.target(), reason.code());
        }
        self.run_reverse(direction, operation, &sorted.ready);
        for step in sorted.taken {
            if self.talk.stopped() {
                return;
            }
            self.reverse_to_taken(direction, operation, step, transfers);
        }
        self.close_gone(direction, operation, sorted.gone);
    }

    fn run_reverse(&mut self, direction: Direction, operation: OperationId, steps: &[ReverseStep]) {
        if steps.is_empty() {
            return;
        }
        let unit = |step: &ReverseStep| Unit {
            from: step.step.source().unwrap_or(Path::new("")).to_owned(),
            to: step.step.target().map(Path::to_owned),
            steps: vec![step.step.clone()],
        };
        let each = steps.iter().filter_map(|step| Some((step.step.source()?.to_owned(), step.clone()))).collect();
        self.journal = Some(Journal::new(operation, Reverses::Each(direction, each)));
        self.run_units(&steps.iter().map(unit).collect::<Vec<_>>(), &mut || {});
    }

    /// Something else has the old name. That takes the usual questions, and often several steps.
    fn reverse_to_taken(
        &mut self,
        direction: Direction,
        operation: OperationId,
        whole: ReverseStep,
        transfers: &mut Transfers,
    ) {
        let (Some(from), Some(to)) = (whole.step.source(), whole.step.target()) else { return };
        let (from, to) = (from.to_owned(), to.to_owned());
        let mode = match whole.step {
            Step::Restore { .. } => Mode::Restore,
            Step::Rename { .. } => Mode::Rename,
            _ => Mode::Move,
        };
        let done_before = self.summary.done;
        self.journal = Some(Journal::new(operation, Reverses::One(direction, whole.clone())));
        transfers.with_mode(mode).run(self, vec![(from.clone(), to)]);
        let held = self.journal.as_mut().map(|journal| std::mem::take(&mut journal.held)).unwrap_or_default();
        let all_gone = look::is_gone(&from);
        // One step that took the whole item, such as to a free name, says best what happened.
        let one = held.iter().find(|(_, step)| held.len() == 1 && step.source() == Some(from.as_path()));
        let closing = one.map_or(whole.step, |(_, step)| step.clone());
        if all_gone && let Some(ids) = self.plan(std::slice::from_ref(&closing)) {
            self.journal = Some(Journal::new(operation, Reverses::Nothing));
            self.mark(ids[0], &closing, None);
            self.summary.done = done_before + 1;
        }
        self.forget(&held.iter().map(|(id, _)| *id).collect::<Vec<_>>());
    }

    /// Tells about items that no longer exist, and closes their steps. Undo would try them forever otherwise.
    pub fn close_gone(&mut self, direction: Direction, operation: OperationId, gone: Vec<ReverseStep>) {
        let mut closing = Vec::new();
        for mut step in gone {
            let Some(path) = step.step.source().map(Path::to_owned) else { continue };
            let to = step.step.target().map(Path::to_owned);
            if !look::drive_is_there(&path) {
                self.fail(&path, to.as_deref(), OperationError::DriveGone.code());
                continue;
            }
            self.fail(&path, to.as_deref(), UndoProblem::Missing.code());
            step.step = Step::Delete { path };
            closing.push(step);
        }
        let marked = self.store(|store| {
            let ids = journal::plan_reverse(store, operation, direction, &closing)?;
            ids.into_iter().try_for_each(|id| journal::mark_done(store, id, None, None))
        });
        self.note_history(marked);
    }
}

fn paths(step: &Step) -> impl Iterator<Item = &Path> {
    [step.source(), step.target()].into_iter().flatten()
}

/// Whether steps on the same paths must not run after `step`.
fn is_not_done(direction: Direction, step: &Step) -> bool {
    let is_there = |path| !matches!(look::look(path), Ok(None));
    // Redo must not remove an old file when the new one is gone. Undo may still bring the old one back.
    step.source().is_some_and(is_there)
        || direction == Direction::Redo && step.target().is_some_and(|path| !is_there(path))
}

/// Takes steps out of `left` that share a path with a stuck one, directly or through another step.
///
/// Replacing a file is three steps. Doing only the later ones would leave a file under the wrong name.
fn leave_out(left: &mut Vec<ReverseStep>, stuck: &mut HashSet<ItemPath>) {
    let mut before = usize::MAX;
    while !stuck.is_empty() && left.len() < before {
        before = left.len();
        left.retain(|step| {
            let is_free = !paths(&step.step).any(|path| stuck.contains(path));
            if !is_free {
                stuck.extend(paths(&step.step).map(Path::to_owned));
            }
            is_free
        });
    }
}

fn sort(steps: &[ReverseStep], changed_is_fine: bool, folders_made: bool) -> Sorted {
    let (mut sorted, mut seen) = (Sorted::default(), Seen::default());
    for step in steps {
        let list = match look::facts(&step.step, &mut seen).map(|facts| check(step, &facts)) {
            Err(reason) => {
                sorted.failed.push((step.clone(), reason));
                continue;
            }
            // Someone else changed the same value since.
            Ok(None) if !changed_is_fine && is_edited_again(&step.step) => &mut sorted.changed,
            Ok(None) => &mut sorted.ready,
            Ok(Some(UndoProblem::Changed)) if changed_is_fine => &mut sorted.ready,
            Ok(Some(UndoProblem::Changed)) => &mut sorted.changed,
            // Windows makes the folder again when it restores, and says why when it cannot.
            Ok(Some(UndoProblem::FolderMissing)) if folders_made || matches!(step.step, Step::Restore { .. }) => {
                &mut sorted.ready
            }
            Ok(Some(UndoProblem::FolderMissing)) => &mut sorted.without_folder,
            Ok(Some(UndoProblem::NameTaken)) => &mut sorted.taken,
            Ok(Some(UndoProblem::Missing)) => &mut sorted.gone,
        };
        list.push(step.clone());
    }
    sorted
}
