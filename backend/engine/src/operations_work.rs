//! One running operation: saves each step, lets Windows do it, and marks how it ended.

use std::{collections::HashMap, fs, ops::Range, path::Path};

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    operations::{
        OperationError as CoreError, Step, check_target,
        journal::{self, Direction, OperationKind, StepId},
        names,
    },
    store::Store,
};
use backend_system::operations::{self as system, OperationError, Outcome};

use super::{
    Event, Failure, Operations, Question, Reply, Summary, Task,
    journal::{Journal, Reverses},
    look,
    talk::Talk,
    transfer::{Mode, Transfers},
    turns::Turn,
    windows::{happened_anyway, landed_elsewhere},
};

/// The new file is complete, but the old one could not go. Both are there.
pub const KEPT_BOTH: &str = "kept_both";
const CANCELLED: &str = "cancelled";

/// The steps for one item. Each starts only when the one before it worked.
pub struct Unit {
    pub from: ItemPath,
    pub to: Option<ItemPath>,
    pub steps: Vec<Step>,
}

pub struct Worker<'a> {
    pub operations: &'a Operations,
    pub talk: &'a Talk<'a>,
    turn: Turn,
    pub journal: Option<Journal>,
    pub summary: Summary,
}

impl<'a> Worker<'a> {
    pub fn new(operations: &'a Operations, talk: &'a Talk<'a>, turn: Turn) -> Self {
        Self { operations, talk, turn, journal: None, summary: Summary::default() }
    }

    /// Does the whole task and always ends with [`Event::Finished`].
    pub fn run(mut self, task: Task) {
        if self.wait_turn() {
            match self.operations.settle() {
                Ok(()) => self.work(task),
                Err(code) => self.summary.problem = Some(code),
            }
        }
        self.summary.cancelled = self.talk.cancelled();
        self.summary.problem = self.summary.problem.or(self.talk.halted());
        self.talk.tell(Event::Finished(self.summary));
    }

    fn work(&mut self, task: Task) {
        match task {
            Task::Copy { items, to } => self.bring_into(Mode::Copy, items, &to),
            Task::Move { items, to } => self.bring_into(Mode::Move, items, &to),
            Task::Again { items, moving } => self.bring(if moving { Mode::Move } else { Mode::Copy }, items),
            Task::Rename { item, name } => self.rename(&item, &name),
            Task::New { inside, name, kind } => self.make(&inside, &name, kind),
            Task::Delete { items, forever } => self.delete(items, forever),
            Task::Restore(items) => self.restore(&items),
            Task::EmptyRecycleBin(drive) => self.empty_bin(drive.as_deref()),
            Task::Undo(id) => self.reverse(Direction::Undo, id),
            Task::Redo(id) => self.reverse(Direction::Redo, id),
        }
    }

    fn bring_into(&mut self, mode: Mode, items: Vec<ItemPath>, folder: &Path) {
        let items = look::without_nested(items);
        let checked = match fs::canonicalize(folder) {
            Ok(real) => check_target(&look::all_real(&items), &real).map_err(|error| error.code()),
            Err(error) => Err(OperationError::from(error).code()),
        };
        if let Err(code) = checked {
            self.summary.problem = Some(code);
            return;
        }
        let named = |item: ItemPath| {
            let to = folder.join(item.file_name()?);
            Some((item, to))
        };
        self.bring(mode, items.into_iter().filter_map(named).collect());
    }

    fn bring(&mut self, mode: Mode, items: Vec<(ItemPath, ItemPath)>) {
        if self.begin(mode.kind()) {
            Transfers::new(mode).run(self, items);
        }
    }

    fn rename(&mut self, item: &Path, name: &str) {
        let to = item.with_file_name(name);
        let taken = matches!(look::look(&to), Ok(Some(_)));
        match names::rename_step(item, name, taken) {
            Ok(None) => {}
            Ok(Some(step)) => {
                if self.begin(OperationKind::Rename) {
                    self.run_units(&[Unit { from: item.into(), to: Some(to), steps: vec![step] }], &mut || {});
                }
            }
            Err(CoreError::NameTaken) => self.bring(Mode::Rename, vec![(item.into(), to)]),
            Err(error) => self.summary.problem = Some(error.code()),
        }
    }

    fn make(&mut self, inside: &Path, name: &str, kind: ItemKind) {
        let taken = |name: &str| !matches!(look::look(&inside.join(name)), Ok(None));
        let name = if taken(name) { names::keep_both_name(name, kind, &taken) } else { name.to_owned() };
        let path = inside.join(name);
        let steps = vec![Step::New { path: path.clone(), kind }];
        if self.begin(OperationKind::New)
            && self.run_units(&[Unit { from: path.clone(), to: None, steps }], &mut || {})
            && self.summary.done == 1
        {
            self.summary.made = Some(path);
        }
    }

    fn restore(&mut self, items: &[ItemPath]) {
        let mut originals = HashMap::new();
        let listed = system::list_recycle_bin(&|| self.talk.stopped(), &mut |batch| {
            originals.extend(batch.into_iter().map(|item| (item.in_bin, item.original)));
        });
        if let Err(reason) = listed {
            self.summary.problem = (reason != OperationError::Cancelled).then_some(reason.code());
            return;
        }
        let mut found = Vec::new();
        for item in items {
            match originals.remove(item) {
                Some(original) => found.push((item.clone(), original)),
                None => self.fail(item, None, OperationError::NotFound.code()),
            }
        }
        self.bring(Mode::Restore, found);
    }

    fn empty_bin(&mut self, drive: Option<&Path>) {
        if self.ask(Question::EmptyRecycleBin) != Some(Reply::Yes) {
            return;
        }
        let job = Job::start(events::OPERATION_RUN);
        match system::empty_recycle_bin(drive) {
            Ok(()) => job.done(None),
            Err(reason) => {
                job.failed(reason.code());
                self.summary.problem = Some(reason.code());
            }
        }
    }

    /// Asks the user, and lets other work go on until the answer is here. `None` when the job was stopped.
    pub fn ask(&mut self, question: Question) -> Option<Reply> {
        self.talk.tell(Event::Ask(question));
        self.wait_reply()
    }

    pub fn wait_reply(&mut self) -> Option<Reply> {
        let line = self.turn.leave();
        let reply = self.talk.wait_reply();
        self.turn = line.join();
        reply.filter(|_| self.wait_turn())
    }

    fn wait_turn(&mut self) -> bool {
        if !self.turn.is_now() {
            self.talk.tell(Event::Waiting);
        }
        self.turn.wait(&|| self.talk.stopped())
    }

    /// Begins an entry in the undo history. False when that failed, and then nothing may be done.
    pub fn begin(&mut self, kind: OperationKind) -> bool {
        let begun = self.store(|store| journal::begin(store, kind));
        self.summary.problem = begun.err();
        self.journal = begun.ok().map(|operation| Journal::new(operation, Reverses::Nothing));
        self.journal.is_some()
    }

    pub fn fail(&mut self, path: &Path, to: Option<&Path>, code: &'static str) {
        self.summary.failed += 1;
        self.talk.failed(vec![Failure { path: path.into(), to: to.map(Path::to_owned), code }]);
    }

    /// Runs all units: first the first step of each, then the second, so that undo can work in batches too.
    ///
    /// `heard` is called often while Windows works. False when nothing was done, because it could not be saved.
    pub fn run_units(&mut self, units: &[Unit], heard: &mut dyn FnMut()) -> bool {
        let mut phases: Vec<Range<usize>> = Vec::new();
        let mut order: Vec<(usize, &Step)> = Vec::new();
        for phase in 0..units.iter().map(|unit| unit.steps.len()).max().unwrap_or(0) {
            let start = order.len();
            order.extend(units.iter().enumerate().filter_map(|(index, unit)| Some((index, unit.steps.get(phase)?))));
            phases.push(start..order.len());
        }
        let steps: Vec<Step> = order.iter().map(|(_, step)| (*step).clone()).collect();
        let Some(ids) = self.plan(&steps) else { return false };

        let mut failed: Vec<Option<&'static str>> = vec![None; units.len()];
        for (phase, range) in phases.into_iter().enumerate() {
            let (ready, given_up): (Vec<_>, Vec<_>) = range.partition(|at| failed[order[*at].0].is_none());
            self.forget(&given_up.iter().map(|at| ids[*at]).collect::<Vec<_>>());
            let batch: Vec<Step> = ready.iter().map(|at| steps[*at].clone()).collect();
            let outcomes = self.perform(&batch, phase > 0, heard);
            let mut not_done = Vec::new();
            for (at, outcome) in ready.into_iter().zip(outcomes) {
                let last = phase + 1 == units[order[at].0].steps.len();
                if let Err(code) = self.settle_step(ids[at], &steps[at], outcome, last, &mut not_done) {
                    failed[order[at].0] = Some(if phase > 0 { KEPT_BOTH } else { code });
                }
            }
            self.forget(&not_done);
        }

        let mut failures = Vec::new();
        for (unit, code) in units.iter().zip(failed) {
            match code.map(|code| if code == CANCELLED { self.talk.halted().unwrap_or(code) } else { code }) {
                None => self.summary.done += 1,
                Some(CANCELLED) => {}
                Some(code) => failures.push(Failure { path: unit.from.clone(), to: unit.to.clone(), code }),
            }
        }
        self.summary.failed += failures.len();
        self.talk.failed(failures);
        true
    }

    /// Saves steps before they are done. `None` means that none may be done.
    pub fn plan(&mut self, steps: &[Step]) -> Option<Vec<StepId>> {
        let journal = self.journal.as_ref()?;
        let planned = self.store(|store| journal.plan(store, steps));
        self.summary.problem = self.summary.problem.or(planned.as_ref().err().copied());
        planned.ok()
    }

    /// Marks one step after Windows did it, or tried to. The error is the reason for the user.
    pub fn settle_step(
        &mut self,
        id: StepId,
        step: &Step,
        outcome: Outcome,
        last: bool,
        not_done: &mut Vec<StepId>,
    ) -> Result<(), &'static str> {
        if let Some(reason) = outcome.failed {
            if happened_anyway(step, &outcome, reason) {
                self.mark(id, step, outcome.now_at.as_deref());
            } else {
                not_done.push(id);
            }
            return Err(reason.code());
        }
        let Some(elsewhere) = landed_elsewhere(step, outcome.now_at.as_deref()) else {
            self.mark(id, step, outcome.now_at.as_deref());
            return Ok(());
        };
        // Something took the name at the last moment, and Windows chose a free one. Undo must know the real one.
        not_done.push(id);
        if let Some(ids) = self.plan(std::slice::from_ref(&elsewhere)) {
            self.mark(ids[0], &elsewhere, None);
        }
        if last { Ok(()) } else { Err(KEPT_BOTH) }
    }

    pub fn mark(&mut self, id: StepId, step: &Step, now_at: Option<&Path>) {
        if let Some(Journal { reverses: Reverses::One(..), held, .. }) = &mut self.journal {
            held.push((id, step.clone()));
            return;
        }
        // Undo only removes these when they still look like this.
        let removes = matches!(step, Step::Copy { .. } | Step::New { .. } | Step::Restore { .. });
        let made = step.target().filter(|_| removes).and_then(|path| look::look_inside(path).ok()?);
        let bin = now_at.filter(|_| matches!(step, Step::Recycle { .. }));
        let marked = self.store(|store| journal::mark_done(store, id, made, bin));
        self.summary.history_problem = self.summary.history_problem.or(marked.err());
    }

    pub fn forget(&mut self, steps: &[StepId]) {
        if !steps.is_empty() {
            let marked = self.store(|store| journal::mark_not_done(store, steps));
            self.summary.history_problem = self.summary.history_problem.or(marked.err());
        }
    }

    pub fn store<T>(&self, work: impl FnOnce(&Store) -> Result<T, CoreError>) -> Result<T, &'static str> {
        self.operations.store(work)
    }
}
