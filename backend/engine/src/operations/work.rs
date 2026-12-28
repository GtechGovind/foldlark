//! One running operation: saves each step, lets Windows do it, and marks how it ended.

use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    fs,
    ops::Range,
    path::Path,
};

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    navigation::is_remote,
    operations::{
        OperationError as CoreError, Stamp, Step, check_target,
        journal::{self, Direction, OperationKind, StepId},
        names,
        queue::Claims,
    },
    store::Store,
};
use backend_system::operations::{OperationError, Outcome, remove_partials};

use super::{
    Care, Event, Failure, Fetched, Operations, Question, Reply, Summary, Task,
    check::{Trouble, trouble},
    claims::claims,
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
    pub turn: Turn,
    pub care: Care,
    pub journal: Option<Journal>,
    pub summary: Summary,
    /// The files inside a copied folder that did not work, by that folder.
    pub inside: RefCell<HashMap<ItemPath, Vec<Failure>>>,
    /// The folder that items are brought into, and what is new in it.
    pub placed: Option<(ItemPath, BTreeSet<ItemPath>)>,
    /// The folder where an archive was unpacked, and how the user knows it.
    pub unpacked: Option<(ItemPath, ItemPath)>,
    /// How servers were after the last batch.
    seen: Seen,
}

impl<'a> Worker<'a> {
    pub fn new(operations: &'a Operations, talk: &'a Talk<'a>, turn: Turn, care: Care) -> Self {
        Self {
            operations,
            talk,
            turn,
            care,
            journal: None,
            summary: Summary::default(),
            inside: RefCell::default(),
            placed: None,
            unpacked: None,
            seen: Seen::default(),
        }
    }

    /// Does the whole task and always ends with [`Event::Finished`].
    pub fn run(mut self, task: Task) {
        if let Task::Open(files) = task {
            // It changes nothing, so it need not wait for a long copy, and nothing waits for it.
            self.turn.claim(Claims::default());
            self.turn.leave();
            self.open(files);
        } else if self.claims_turn(&task) {
            match self.operations.settle() {
                Ok(()) => self.work(task),
                Err(code) => self.summary.problem = Some(code),
            }
        }
        // Before the end is told, so that the rows show the marks where the items are now.
        self.operations.marks_moved();
        self.summary.cancelled |= self.talk.cancelled();
        self.summary.problem = self.summary.problem.or(self.talk.halted());
        self.talk.tell(Event::Finished(self.summary));
    }

    /// Says what `task` will touch and waits until nobody else needs that.
    fn claims_turn(&mut self, task: &Task) -> bool {
        self.turn.claim(claims(task, &self.operations.archives));
        self.wait_turn()
    }

    fn work(&mut self, task: Task) {
        if let Some(code) = self.off_disk(&task) {
            return self.refuse(code);
        }
        match task {
            Task::Copy { items, to } => self.bring_into(Mode::Copy, items, &to),
            Task::Move { items, to } => self.bring_into(Mode::Move, items, &to),
            Task::Again { items, moving } => self.bring_again(if moving { Mode::Move } else { Mode::Copy }, items),
            Task::Rename { item, name } => {
                self.note_new_in(item.parent().unwrap_or(&item), |this| this.rename(&item, &name));
                // Not always the name that was typed, when that one was taken.
                self.summary.made = self.summary.placed.first().cloned();
            }
            Task::RenameMany(items) => self.rename_many(&items),
            Task::New { inside, name, kind } => self.make_new(&inside, &name, kind),
            Task::NewFrom { inside, name, template } => self.make_from(&inside, &name, template),
            Task::Link { items, to, kind } => self.link(items, &to, kind),
            Task::Gather { items, name } => self.gather(items, &name),
            Task::Save { inside, name, content } => self.save(&inside, &name, &content),
            Task::Pictures { items, change, replace } => self.change_pictures(&items, &change, replace),
            Task::Sort(files) => self.sort(files),
            Task::Split { item, size } => self.split(&item, size),
            Task::Join(first) => self.join(&first),
            Task::Nest { folder, names } => self.nest(&folder, &names),
            Task::Delete { items, forever, ask } => self.delete(items, forever, ask),
            Task::DeleteCopies { copies, forever } => self.delete_copies(copies, forever),
            Task::Sync { folders, changes } => self.sync(&folders, &changes),
            Task::Edit { items, changes, inside } => self.edit(items, &changes, inside),
            Task::Restore(items) => self.restore(&items),
            Task::Import(import) => self.import(&import),
            Task::EmptyRecycleBin(drive) => self.empty_bin(drive.as_deref()),
            Task::Open(files) => self.open(files),
            Task::Undo(id) => self.reverse(Direction::Undo, id),
            Task::Redo(id) => self.reverse(Direction::Redo, id),
            Task::ForgetHistory => {
                if let Err(code) = self.store(|store| journal::shorten(store, 0)) {
                    self.refuse(code);
                }
            }
            Task::Extract { archives, to, layout } => self.extract(&archives, &to, layout),
            Task::Pack { items, to, how } => self.pack(items, &to, how),
            Task::Burn(items) => self.collect_for_disc(items),
            Task::Test(archives) => self.test_archives(&archives),
            Task::Fetch { items, reason } => self.fetch(&items, reason == Fetched::Open),
            Task::Admin(task) => self.admin(task),
        }
    }

    /// Why a task that opens files itself cannot work where they are.
    fn off_disk(&self, task: &Task) -> Option<&'static str> {
        let beside = |item: &ItemPath| self.operations.why_not_on_disk(item.parent()?);
        match task {
            Task::Pictures { items, .. } => items.iter().find_map(beside),
            Task::Split { item, .. } | Task::Join(item) => beside(item),
            _ => None,
        }
    }

    /// Asks before much of `items` is brought here from the cloud. With a folder, they move there.
    pub fn may_download(&mut self, items: &[ItemPath], to: Option<&Path>) -> bool {
        let download = (self.operations.downloads)(items, to, &|| self.talk.stopped());
        !self.talk.stopped() && (!download.must_ask() || self.ask(Question::Download(download)) == Some(Reply::Yes))
    }

    pub fn bring_into(&mut self, mode: Mode, items: Vec<ItemPath>, folder: &Path) {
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
        // Moving within one cloud folder downloads nothing.
        let to = (mode == Mode::Move).then_some(folder);
        if !self.may_download(&items, to) {
            return;
        }
        let named = |item: ItemPath| {
            let to = folder.join(item.file_name()?);
            Some((item, to))
        };
        let items: Vec<_> = items.into_iter().filter_map(named).collect();
        // What an archive takes and needs is checked by the program that reads it.
        let is_packed = items.first().is_some_and(|(from, _)| self.operations.archives.is_inside(from));
        if is_packed || self.agrees(mode, &items) {
            self.note_new_in(folder, |this| this.bring(mode, items));
        }
    }

    /// Goes on with items that did not work before. What is complete there already is only counted.
    fn bring_again(&mut self, mode: Mode, items: Vec<(ItemPath, ItemPath)>) {
        let archives = &self.operations.archives;
        if items.first().is_some_and(|(from, to)| archives.is_inside(from) || archives.is_inside(to)) {
            return self.bring(mode, items);
        }
        if !self.agrees(mode, &items) || !self.begin(mode.kind()) {
            return;
        }
        Transfers::new(mode).again().run(self, items.clone());
        if !self.talk.stopped() && self.summary.failed == 0 {
            // The source may have changed since. Then the old part is of no use.
            items.iter().filter(|(_, to)| !is_remote(to)).for_each(|(_, to)| remove_partials(to));
        }
    }

    /// Looks for trouble before a long copy, and asks when there is some.
    fn agrees(&mut self, mode: Mode, items: &[(ItemPath, ItemPath)]) -> bool {
        let trouble = trouble(items, mode == Mode::Move, self.talk);
        self.accepts(trouble)
    }

    /// Asks whether to do the rest when some of it will not work.
    pub fn accepts(&mut self, trouble: Trouble) -> bool {
        trouble.is_none() || self.ask(Question::Trouble(trouble)) == Some(Reply::Yes)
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
        self.turn.leave();
        let reply = self.talk.wait_reply();
        self.turn.come_back();
        reply.filter(|_| self.wait_turn())
    }

    fn wait_turn(&mut self) -> bool {
        self.turn.wait(&|| self.talk.stopped(), &|| self.talk.tell(Event::Waiting))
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
                let place = place_of(&steps[at], &outcome);
                if let Err(code) = self.settle_step(ids[at], &steps[at], outcome, last, &mut not_done) {
                    failed[order[at].0] = Some(match steps[at] {
                        // Nothing old was to be removed.
                        Step::New { .. } => code,
                        _ if phase > 0 => KEPT_BOTH,
                        _ => code,
                    });
                } else if let Some(place) = place.filter(|_| last) {
                    self.note_placed(&place);
                }
            }
            self.forget(&not_done);
        }

        let mut failures = Vec::new();
        for (unit, code) in units.iter().zip(failed) {
            match code.map(|code| if code == CANCELLED { self.talk.halted().unwrap_or(code) } else { code }) {
                None => self.summary.done += 1,
                Some(CANCELLED) => {}
                Some(code) => match self.inside.get_mut().remove(&unit.from) {
                    // Those files say more than their folder, and only they have to be tried again.
                    Some(files) => failures
                        .extend(files.into_iter().map(|file| Failure { path: self.known_as(&file.path), ..file })),
                    None => failures.push(Failure { path: self.known_as(&unit.from), to: unit.to.clone(), code }),
                },
            }
        }
        self.summary.failed += failures.len();
        self.talk.failed(failures);
        true
    }

    /// Of something inside a folder, that folder is what the user sees.
    fn note_placed(&mut self, place: &Path) {
        if let Some((folder, placed)) = &mut self.placed
            && let Some(first) = place.strip_prefix(&*folder).ok().and_then(|inside| inside.components().next())
        {
            placed.insert(folder.join(first));
        }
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
        let removes = matches!(
            step,
            Step::Copy { .. } | Step::New { .. } | Step::Restore { .. } | Step::Unpack { .. } | Step::Link { .. }
        );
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

/// Where the item of a finished step is, when Windows gave it another name too.
fn place_of(step: &Step, outcome: &Outcome) -> Option<ItemPath> {
    let planned = step.target()?;
    let name = outcome.now_at.as_deref().and_then(Path::file_name);
    Some(name.map_or_else(|| planned.to_owned(), |name| planned.with_file_name(name)))
}
