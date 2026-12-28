//! Brings items to a new place: copies, moves, restores, and renames to a taken name.
//!
//! Items without a conflict go first. Questions are asked at once and answered while files are copied.

use std::{collections::HashSet, path::Path};

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    navigation::is_remote,
    operations::{
        Step,
        conflicts::{Conflict, Conflicts, Decision},
        journal::OperationKind,
        names::keep_both_name,
    },
};
use backend_system::operations::OperationError;

use super::{
    ask::Ask,
    look,
    seen::Seen,
    work::{Unit, Worker},
};

/// Replacing takes three steps for each file. After this many files one round is complete, so a cancel is quick.
const ROUND: usize = 64;

type Pair = (ItemPath, ItemPath);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Copy,
    Move,
    Restore,
    Rename,
    /// From the folder where an archive was unpacked.
    Unpack,
}

impl Mode {
    pub fn kind(self) -> OperationKind {
        match self {
            Self::Copy => OperationKind::Copy,
            Self::Move => OperationKind::Move,
            Self::Restore => OperationKind::Restore,
            Self::Rename => OperationKind::Rename,
            Self::Unpack => OperationKind::Extract,
        }
    }

    fn step(self, from: ItemPath, to: ItemPath, replace: bool) -> Step {
        match self {
            Self::Copy => Step::Copy { from, to, replace },
            Self::Restore => Step::Restore { bin: from, to },
            Self::Unpack if !replace => Step::Unpack { from, to },
            Self::Move | Self::Rename | Self::Unpack => Step::Move { from, to, replace },
        }
    }
}

pub struct Transfers {
    mode: Mode,
    ask: Ask,
    /// Names given away already. Two items must never be sent to the same one.
    claimed: HashSet<String>,
    free: Vec<Pair>,
    /// Same name and size. Comparing takes time, so other files go first.
    compare: Vec<Conflict>,
    /// Items to look at once the current ones are done.
    later: Vec<Pair>,
    /// Folders whose content was moved into an existing one.
    merged: Vec<ItemPath>,
    /// A second try: files that are complete there came with the first one.
    again: bool,
    /// One log line pair around everything, once a question is asked: the answers belong to one action.
    job: Option<Job>,
}

impl Transfers {
    pub fn new(mode: Mode) -> Self {
        let ask =
            Ask { conflicts: Conflicts::new(mode != Mode::Copy), decided: Vec::new(), shown: false, has_bin: |_| true };
        Self {
            mode,
            ask,
            claimed: HashSet::new(),
            free: Vec::new(),
            compare: Vec::new(),
            later: Vec::new(),
            merged: Vec::new(),
            again: false,
            job: None,
        }
    }

    pub fn again(mut self) -> Self {
        self.again = true;
        self
    }

    /// The same questions for items that go another way. "Do the same for the rest" stays.
    pub fn with_mode(&mut self, mode: Mode) -> &mut Self {
        self.mode = mode;
        self
    }

    /// Brings every item to its new full path. Returns when all is done, answered and failed.
    pub fn run(&mut self, worker: &mut Worker, items: Vec<Pair>) {
        self.ask.has_bin = worker.operations.has_bin;
        self.claimed.clear();
        self.later = items;
        while !worker.talk.stopped() {
            // Only now, because a later item may want a name that an open question is about.
            if self.ask.conflicts.waiting() == 0 && !self.later.is_empty() {
                self.claimed.clear();
                let items = std::mem::take(&mut self.later);
                self.scan(worker, items);
            }
            self.ask.poll(worker.talk);
            let step = |(from, to): Pair| Unit {
                steps: vec![self.mode.step(from.clone(), to.clone(), false)],
                from,
                to: Some(to),
            };
            let free: Vec<Unit> = std::mem::take(&mut self.free).into_iter().map(step).collect();
            self.run_units(worker, &free);
            self.compare(worker);
            while !self.ask.decided.is_empty() && !worker.talk.stopped() {
                let round = self.ask.decided.len().min(ROUND);
                let decided: Vec<_> = self.ask.decided.drain(..round).collect();
                let units = self.units(worker, decided);
                self.run_units(worker, &units);
            }
            if self.ask.conflicts.waiting() > 0 {
                self.ask.poll(worker.talk);
                if self.ask.decided.is_empty() {
                    match worker.wait_reply() {
                        Some(reply) => self.ask.take(reply),
                        None => break,
                    }
                }
            } else if self.later.is_empty() && self.ask.decided.is_empty() {
                break;
            }
        }
        self.remove_merged(worker);
        if let Some(job) = self.job.take()
            && !worker.talk.cancelled()
        {
            match worker.summary.problem.or(worker.talk.halted()) {
                Some(code) => job.failed(code),
                None => job.done(Some(worker.summary.done as u64)),
            }
        }
    }

    fn run_units(&mut self, worker: &mut Worker, units: &[Unit]) {
        if !units.is_empty() {
            let talk = worker.talk;
            worker.run_units(units, &mut || self.ask.poll(talk));
        }
    }

    /// Looks at every item before the work starts, and at the content of folders that are there already.
    fn scan(&mut self, worker: &mut Worker, items: Vec<Pair>) {
        let mut stack = items;
        stack.reverse();
        let mut seen = Seen::default();
        while let Some((from, to)) = stack.pop() {
            if worker.talk.stopped() {
                return;
            }
            let incoming = match seen.look(&from).and_then(|item| item.ok_or(OperationError::NotFound)) {
                Ok(incoming) => incoming,
                Err(reason) => {
                    worker.fail(&from, Some(&to), reason.code());
                    continue;
                }
            };
            if !self.claimed.insert(key(&to)) {
                self.later.push((from, to));
                continue;
            }
            let existing = match seen.look(&to) {
                Ok(Some(existing)) => existing,
                Ok(None) => {
                    self.free.push((from, to));
                    continue;
                }
                Err(reason) => {
                    worker.fail(&from, Some(&to), reason.code());
                    continue;
                }
            };
            // Through a link, another path can lead to the item itself. It must never replace itself.
            let to = if look::is_same_place(&from, &to) { from.clone() } else { to };
            let both_files = incoming.kind == ItemKind::File && existing.kind == ItemKind::File;
            if both_files && self.again && self.mode == Mode::Copy && incoming == existing && from != to {
                worker.summary.done += 1;
                continue;
            }
            let conflict = Conflict { from, to, incoming, existing };
            if both_files && incoming.size == existing.size && conflict.from != conflict.to {
                self.compare.push(conflict);
            } else {
                stack.extend(self.found(worker, conflict, false).into_iter().rev());
            }
        }
    }

    fn compare(&mut self, worker: &mut Worker) {
        for conflict in std::mem::take(&mut self.compare) {
            if worker.talk.stopped() {
                return;
            }
            let identical = look::is_identical(&conflict.from, &conflict.to, &|| worker.talk.stopped());
            self.found(worker, conflict, identical);
            self.ask.poll(worker.talk);
        }
    }

    /// Asks about a conflict or decides it. Returns what is inside when two folders become one.
    fn found(&mut self, worker: &mut Worker, conflict: Conflict, identical: bool) -> Vec<Pair> {
        let folders = conflict.incoming.kind == ItemKind::Folder && conflict.existing.kind == ItemKind::Folder;
        if !folders && !identical && conflict.from != conflict.to && self.job.is_none() {
            self.job = Some(Job::start(events::OPERATION_RUN));
        }
        let decision = match self.ask.conflicts.found(conflict.clone(), identical) {
            None => return Vec::new(),
            Some(Decision::Merge) => match self.mode {
                Mode::Copy | Mode::Move | Mode::Unpack => return self.merge(worker, conflict),
                // The bin has no path to single items inside a folder. Next to the other one nothing is lost.
                Mode::Restore => Decision::KeepBoth,
                Mode::Rename => {
                    worker.fail(&conflict.from, Some(&conflict.to), "name_taken");
                    return Vec::new();
                }
            },
            Some(decision) => decision,
        };
        self.ask.decided.push((conflict, decision));
        Vec::new()
    }

    fn merge(&mut self, worker: &mut Worker, conflict: Conflict) -> Vec<Pair> {
        let Conflict { from, to, .. } = conflict;
        let names = match look::children(&from) {
            Ok(names) => names,
            Err(reason) => {
                worker.fail(&from, Some(&to), reason.code());
                return Vec::new();
            }
        };
        let inside = names.into_iter().map(|name| (from.join(&name), to.join(name))).collect();
        if self.mode == Mode::Move && !self.merged.iter().any(|folder| from.starts_with(folder)) {
            self.merged.push(from);
        }
        inside
    }

    /// The steps for what was decided. Counts what is left alone.
    fn units(&mut self, worker: &mut Worker, decided: Vec<(Conflict, Decision)>) -> Vec<Unit> {
        let mut units = Vec::new();
        for (conflict, decision) in decided {
            match decision {
                Decision::Skip | Decision::Merge => {
                    worker.summary.skipped += 1;
                    // An empty folder inside would look like a part of the shell.
                    self.merged.retain(|shell| !conflict.from.starts_with(shell));
                }
                Decision::SkipIdentical if self.again => worker.summary.done += 1,
                Decision::SkipIdentical => worker.summary.identical += 1,
                // The answer was about the file on the screen. If that one changed, look again.
                Decision::Replace if look::look(&conflict.to) != Ok(Some(conflict.existing)) => {
                    self.later.push((conflict.from, conflict.to));
                }
                Decision::Replace | Decision::KeepBoth => {
                    let free = self.free_name(&conflict);
                    let has_bin = (self.ask.has_bin)(&conflict.to);
                    let mut steps = self.ask.conflicts.steps(&conflict, decision, &free, has_bin);
                    if let Some(Step::Move { from, to, replace }) = steps.first().cloned()
                        // Taking an item out of the bin never replaces, but moving it can.
                        && !(replace && self.mode == Mode::Restore)
                    {
                        steps[0] = self.mode.step(from, to, replace);
                    }
                    units.push(Unit { from: conflict.from, to: Some(conflict.to), steps });
                }
            }
        }
        units
    }

    fn free_name(&mut self, conflict: &Conflict) -> ItemPath {
        let name = conflict.to.file_name().unwrap_or_default().to_string_lossy();
        let path = |name: &str| conflict.to.with_file_name(name);
        let taken = |name: &str| self.claimed.contains(&key(&path(name))) || look::look(&path(name)) != Ok(None);
        let free = path(&keep_both_name(&name, conflict.incoming.kind, &taken));
        self.claimed.insert(key(&free));
        free
    }

    /// After a merge the moved folder is only a shell. It goes too, unless something is still inside.
    fn remove_merged(&mut self, worker: &mut Worker) {
        for folder in std::mem::take(&mut self.merged) {
            if worker.talk.stopped() || !look::only_folders(&folder) {
                continue;
            }
            let recycle = (self.ask.has_bin)(&folder);
            let step =
                if recycle { Step::Recycle { path: folder.clone() } } else { Step::Delete { path: folder.clone() } };
            let Some(ids) = worker.plan(std::slice::from_ref(&step)) else { return };
            let outcome = if recycle || is_remote(&folder) {
                worker.perform(std::slice::from_ref(&step), true, &mut || {}).remove(0)
            } else {
                backend_system::operations::Outcome { now_at: None, failed: look::remove_empty(&folder).err() }
            };
            let mut not_done = Vec::new();
            // An empty folder that stays is not worth a message.
            let _ = worker.settle_step(ids[0], &step, outcome, true, &mut not_done);
            worker.forget(&not_done);
        }
    }
}

/// Paths that Windows may treat as the same give the same key.
fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}
