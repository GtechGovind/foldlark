//! One running operation: saves each step, lets Windows do it, and marks how it ended.

use std::{fs, ops::Range, path::Path};

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    navigation::is_remote,
    operations::{
        OperationError as CoreError, Stamp, Step, check_target,
        journal::{self, Direction, OperationKind, StepId},
        names,
    },
    store::Store,
};
use backend_system::{
    operations::{self as system, OperationError, Outcome},
    shell::{Template, TemplateContent},
};

use super::{
    Event, Failure, Fetched, Operations, Question, Reply, Summary, Task,
    journal::{Journal, Reverses},
    look,
    seen::Seen,
    settle::name_beside,
    talk::Talk,
    transfer::{Mode, Transfers},
    turns::Turn,
    windows::{happened_anyway, landed_elsewhere},
};
use crate::archives::{CANCELLED, READ_ONLY};

/// The new file is complete, but the old one could not go. Both are there.
pub const KEPT_BOTH: &str = "kept_both";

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
    /// The folder where an archive was unpacked, and how the user knows it.
    pub unpacked: Option<(ItemPath, ItemPath)>,
    /// How servers were after the last batch.
    seen: Seen,
}

impl<'a> Worker<'a> {
    pub fn new(operations: &'a Operations, talk: &'a Talk<'a>, turn: Turn) -> Self {
        let (summary, seen) = (Summary::default(), Seen::default());
        Self { operations, talk, turn, journal: None, summary, unpacked: None, seen }
    }

    /// Does the whole task and always ends with [`Event::Finished`].
    pub fn run(mut self, task: Task) {
        if let Task::Open(files) = task {
            // It changes nothing, so it need not wait for a long copy, and nothing waits for it.
            self.turn.leave();
            self.open(files);
        } else if self.wait_turn() {
            match self.operations.settle() {
                Ok(()) => self.work(task),
                Err(code) => self.summary.problem = Some(code),
            }
        }
        self.summary.cancelled |= self.talk.cancelled();
        self.summary.problem = self.summary.problem.or(self.talk.halted());
        self.talk.tell(Event::Finished(self.summary));
    }

    fn work(&mut self, task: Task) {
        match task {
            Task::Copy { items, to } => self.bring_into(Mode::Copy, items, &to),
            Task::Move { items, to } => self.bring_into(Mode::Move, items, &to),
            Task::Again { items, moving } => self.bring(if moving { Mode::Move } else { Mode::Copy }, items),
            Task::Rename { item, name } => self.rename(&item, &name),
            Task::New { inside, name, kind } => {
                if self.operations.archives.split(&inside).is_some() {
                    self.make_packed(&inside, &name, kind);
                } else {
                    self.make(&inside, &name, kind, |path| Step::New { path, kind });
                }
            }
            Task::NewFrom { inside, name, template } => self.make_from(&inside, &name, template),
            Task::Nest { folder, names } => self.nest(&folder, &names),
            Task::Delete { items, forever, ask } => self.delete(items, forever, ask),
            Task::Edit { items, changes, inside } => self.edit(items, &changes, inside),
            Task::Restore(items) => self.restore(&items),
            Task::EmptyRecycleBin(drive) => self.empty_bin(drive.as_deref()),
            Task::Open(files) => self.open(files),
            Task::Undo(id) => self.reverse(Direction::Undo, id),
            Task::Redo(id) => self.reverse(Direction::Redo, id),
            Task::Extract { archives, to, layout } => self.extract(&archives, &to, layout),
            Task::Pack { items, to, how } => self.pack(items, &to, how),
            Task::Test(archives) => self.test_archives(&archives),
            Task::Fetch { items, reason } => self.fetch(&items, reason == Fetched::Open),
            Task::Admin(task) => self.admin(task),
        }
    }

    fn bring_into(&mut self, mode: Mode, items: Vec<ItemPath>, folder: &Path) {
        let items = look::without_nested(items);
        if self.operations.archives.split(folder).is_some() {
            return self.add_to_archive(mode == Mode::Move, items, folder);
        }
        let real = if is_remote(folder) {
            match look::look(folder) {
                Ok(Some(Stamp { kind: ItemKind::Folder, .. })) => Ok(folder.to_owned()),
                Ok(_) => Err(OperationError::NotFound),
                Err(reason) => Err(reason),
            }
        } else {
            fs::canonicalize(folder).map_err(OperationError::from)
        };
        let checked = real
            .map_err(|reason| reason.code())
            .and_then(|real| check_target(&look::all_real(&items), &real).map_err(|error| error.code()));
        if let Err(code) = checked {
            return self.refuse(code);
        }
        let named = |item: ItemPath| {
            let to = folder.join(item.file_name()?);
            Some((item, to))
        };
        self.bring(mode, items.into_iter().filter_map(named).collect());
    }

    pub fn bring(&mut self, mode: Mode, items: Vec<(ItemPath, ItemPath)>) {
        if items.first().is_some_and(|(_, to)| self.operations.archives.is_inside(to)) {
            return self.add_again(mode == Mode::Move, items);
        }
        if items.first().is_some_and(|(from, _)| self.operations.archives.is_inside(from)) {
            // Only copies come out of an archive. Taking something away from it is a delete.
            return if mode == Mode::Copy { self.take_out(items) } else { self.refuse(READ_ONLY) };
        }
        if self.begin(mode.kind()) {
            Transfers::new(mode).run(self, items);
        }
    }

    fn rename(&mut self, item: &Path, name: &str) {
        let to = item.with_file_name(name);
        if self.operations.archives.is_inside(item) {
            return self.rename_packed(item, name);
        }
        let taken = matches!(look::look(&to), Ok(Some(_)));
        match names::rename_step(item, name, taken) {
            Ok(None) => {}
            Ok(Some(step)) => {
                if self.begin(OperationKind::Rename) {
                    self.run_units(&[Unit { from: item.into(), to: Some(to), steps: vec![step] }], &mut || {});
                }
            }
            Err(CoreError::NameTaken) => self.bring(Mode::Rename, vec![(item.into(), to)]),
            Err(error) => self.refuse(error.code()),
        }
    }

    fn make_from(&mut self, inside: &Path, name: &str, template: Template) {
        if self.operations.archives.split(inside).is_some() {
            return self.refuse("not_supported");
        }
        let name = format!("{name}{}", template.ending);
        let copy = |from: ItemPath| move |to| Step::Copy { from, to, replace: false };
        match template.content {
            TemplateContent::Nothing => {
                self.make(inside, &name, ItemKind::File, |path| Step::New { path, kind: ItemKind::File });
            }
            TemplateContent::CopyOf(file) => self.make(inside, &name, ItemKind::File, copy(file)),
            TemplateContent::Bytes(bytes) => {
                // As a file of ours it is copied like any other, so undo knows it too.
                let folder = self.operations.shared.data.join("templates");
                let file = folder.join(format!("new{}", template.ending));
                match fs::create_dir_all(&folder).and_then(|()| fs::write(&file, bytes)) {
                    Ok(()) => self.make(inside, &name, ItemKind::File, copy(file)),
                    Err(error) => self.refuse(OperationError::from(error).code()),
                }
            }
        }
    }

    /// Makes an item called `name`, or with a number when that is taken.
    fn make(&mut self, inside: &Path, name: &str, kind: ItemKind, step: impl FnOnce(ItemPath) -> Step) {
        let taken = |name: &str| !matches!(look::look(&inside.join(name)), Ok(None));
        let name = if taken(name) { names::keep_both_name(name, kind, &taken) } else { name.to_owned() };
        let path = inside.join(name);
        let steps = vec![step(path.clone())];
        if self.begin(OperationKind::New)
            && self.run_units(&[Unit { from: path.clone(), to: None, steps }], &mut || {})
            && self.summary.done == 1
        {
            self.summary.made = Some(path);
        }
    }

    /// Folders that are there already are used. The new one becomes the first that is not.
    fn nest(&mut self, folder: &Path, names: &[String]) {
        if self.operations.archives.split(folder).is_some() || is_remote(folder) {
            return self.refuse("not_supported");
        }
        if let Some(error) = names.iter().find_map(|name| names::check_name(name).err()) {
            return self.refuse(error.code());
        }
        let Some(inside) = folder.parent() else { return };
        let mut path = inside.to_path_buf();
        let paths = names.iter().map(|name| {
            path.push(name);
            path.clone()
        });
        let paths: Vec<_> = paths.collect();
        let is_folder = |path: &&ItemPath| matches!(look::look(path), Ok(Some(now)) if now.kind == ItemKind::Folder);
        let there = paths.iter().take_while(is_folder).count();
        let (known, new) = paths.split_at(there);
        if !new.first().is_some_and(|first| matches!(look::look(first), Ok(None))) {
            return self.refuse(CoreError::NameTaken.code());
        }
        // The first name can be the one it has.
        let old = folder.file_name().map(|name| name.to_string_lossy()).unwrap_or_default();
        let is_named = names::is_same_name(&names[0], &old);
        let make = |path: &ItemPath| Step::New { path: path.clone(), kind: ItemKind::Folder };
        let first = match &new[0] {
            first if is_named => make(first),
            to if known.is_empty() => Step::Rename { from: folder.into(), to: to.clone() },
            to => Step::Move { from: folder.into(), to: to.clone(), replace: false },
        };
        // Undo takes the others away with the second one, so they need no steps of their own.
        let steps = std::iter::once(first).chain(new.get(1).map(make)).collect();
        if self.begin(OperationKind::New)
            && self.run_units(&[Unit { from: folder.into(), to: None, steps }], &mut || {})
            && self.summary.done == 1
        {
            let made = new.iter().skip(2).try_for_each(|path| {
                system::create(path, ItemKind::Folder).map(|_| ()).map_err(|reason| (path, reason.code()))
            });
            if let Err((path, code)) = made {
                self.summary.done = 0;
                self.fail(path, None, code);
            }
        }
    }

    /// Ends the job for a reason that Windows was not asked about, so nobody has logged it yet.
    pub fn refuse(&mut self, code: &'static str) {
        Job::start(events::OPERATION_RUN).failed(code);
        self.summary.problem.get_or_insert(code);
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
        match begun {
            Ok(operation) => self.journal = Some(Journal::new(operation, Reverses::Nothing)),
            Err(code) => self.refuse(code),
        }
        begun.is_ok()
    }

    pub fn fail(&mut self, path: &Path, to: Option<&Path>, code: &'static str) {
        self.summary.failed += 1;
        self.talk.failed(vec![Failure { path: self.known_as(path), to: to.map(Path::to_owned), code }]);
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
            self.seen = Seen::default();
            let mut not_done = Vec::new();
            for (at, outcome) in ready.into_iter().zip(outcomes) {
                let last = phase + 1 == units[order[at].0].steps.len();
                if let Err(code) = self.settle_step(ids[at], &steps[at], outcome, last, &mut not_done) {
                    failed[order[at].0] = Some(match steps[at] {
                        // Nothing old was to be removed.
                        Step::New { .. } => code,
                        _ if phase > 0 => KEPT_BOTH,
                        _ => code,
                    });
                }
            }
            self.forget(&not_done);
        }

        let mut failures = Vec::new();
        for (unit, code) in units.iter().zip(failed) {
            match code.map(|code| if code == CANCELLED { self.talk.halted().unwrap_or(code) } else { code }) {
                None => self.summary.done += 1,
                Some(CANCELLED) => {}
                Some(code) => {
                    failures.push(Failure { path: self.known_as(&unit.from), to: unit.to.clone(), code });
                }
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
        if let Err(code) = planned {
            self.refuse(code);
        }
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
            // Moved from another drive, but the old file is busy: the only copy now has a temporary name.
            if let (Step::Move { from, to, replace: true }, Some(waiting)) = (step, &outcome.now_at)
                && let Ok(to) = name_beside(waiting, to)
            {
                self.mark_instead(id, &Step::Move { from: from.clone(), to, replace: false }, not_done);
                return Err(KEPT_BOTH);
            }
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
        self.mark_instead(id, &elsewhere, not_done);
        if last { Ok(()) } else { Err(KEPT_BOTH) }
    }

    /// Saves what really happened in place of the planned step.
    fn mark_instead(&mut self, planned: StepId, happened: &Step, not_done: &mut Vec<StepId>) {
        not_done.push(planned);
        if let Some(ids) = self.plan(std::slice::from_ref(happened)) {
            self.mark(ids[0], happened, None);
        }
    }

    pub fn mark(&mut self, id: StepId, step: &Step, now_at: Option<&Path>) {
        if let Some(Journal { reverses: Reverses::One(..), held, .. }) = &mut self.journal {
            held.push((id, step.clone()));
            return;
        }
        // Undo only removes these when they still look like this.
        let removes = matches!(step, Step::Copy { .. } | Step::New { .. } | Step::Restore { .. } | Step::Unpack { .. });
        let made = step.target().filter(|_| removes).and_then(|path| self.seen.look_inside(path).ok()?);
        let bin = now_at.filter(|_| matches!(step, Step::Recycle { .. }));
        let marked = self.store(|store| journal::mark_done(store, id, made, bin));
        self.note_history(marked);
    }

    pub fn forget(&mut self, steps: &[StepId]) {
        if !steps.is_empty() {
            let marked = self.store(|store| journal::mark_not_done(store, steps));
            self.note_history(marked);
        }
    }

    /// Remembers and logs the first reason why undo may not know everything.
    pub fn note_history(&mut self, marked: Result<(), &'static str>) {
        if let (Err(code), None) = (marked, self.summary.history_problem) {
            Job::start(events::OPERATION_RUN).failed(code);
            self.summary.history_problem = Some(code);
        }
    }

    pub fn store<T>(&self, work: impl FnOnce(&Store) -> Result<T, CoreError>) -> Result<T, &'static str> {
        self.operations.store(work)
    }
}
