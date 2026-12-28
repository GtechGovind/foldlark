//! Gives many items new names, and takes that back. Everything is checked before the first name changes.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    path::Path,
    time::{Duration, Instant},
};

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
    operations::{
        Step, is_same,
        journal::{Direction, OperationId, OperationKind, StepId},
        journal_many::{mark_renamed, unmark},
        rename_many::{Names, NewName, check_names, linked, rename_steps},
        undo::ReverseStep,
    },
};
use backend_system::operations::{OperationError, Progress, rename_quickly};

use super::{
    Failure,
    journal::{Journal, Reverses},
    look,
    remote::is_on_server,
    work::Worker,
};
use crate::archives::Archives;

/// The folder is not as it was when the user chose the names.
pub const NAMES_CLASH: &str = "names_clash";
/// This many single renames are marked together. If the app is killed, the next start finds out about them.
const BATCH: usize = 200;
const TELL_EVERY: Duration = Duration::from_millis(100);

/// Why an item is not renamed, if it is not.
pub type Checked = Vec<Option<&'static str>>;

/// Looks at the disk and says what stands in the way of each new name, with all names in the folders.
pub fn check(archives: &Archives, items: &[NewName]) -> (Checked, Names) {
    let job = Job::start(events::OPERATION_CHECK);
    let mut names = Names::default();
    let mut folders: HashMap<&Path, Result<HashSet<ItemPath>, &'static str>> = HashMap::new();
    for folder in items.iter().filter_map(|(item, _)| item.parent()) {
        folders.entry(folder).or_insert_with(|| {
            let all = children(archives, folder)?;
            let text: Vec<_> = all.iter().map(|name| name.to_string_lossy()).collect();
            names.add(folder, text.iter().map(AsRef::as_ref));
            Ok(all.into_iter().collect())
        });
    }
    let is_there = |item: &Path| match (item.file_name(), item.parent().and_then(|folder| folders.get(folder))) {
        (Some(name), Some(Ok(all))) if all.contains(Path::new(name)) => None,
        (Some(_), Some(Ok(_))) if archives.is_inside(item) => Some(OperationError::NotFound.code()),
        // Written in another way, such as with other capitals. Then the disk has to say.
        (Some(_), Some(Ok(_))) => match look::look(item) {
            Ok(Some(_)) => None,
            Ok(None) => Some(OperationError::NotFound.code()),
            Err(error) => Some(error.code()),
        },
        (_, Some(Err(code))) => Some(*code),
        _ => Some(OperationError::NotFound.code()),
    };
    let missing = items.iter().map(|(item, _)| is_there(item));
    let checked = check_names(items, &names).into_iter().map(|error| error.map(|error| error.code()));
    let checked = missing.zip(checked).map(|(missing, clash)| missing.or(clash)).collect();
    job.done(Some(items.len() as u64));
    (checked, names)
}

fn children(archives: &Archives, folder: &Path) -> Result<Vec<ItemPath>, &'static str> {
    if archives.split(folder).is_none() {
        return look::children(folder).map_err(|error| error.code());
    }
    let (items, _) = archives.list(folder, &|| false)?;
    Ok(items.into_iter().map(|item| item.name.into()).collect())
}

/// Steps in the order they run, with their numbers in the journal once they are saved there.
struct Renames {
    steps: Vec<Step>,
    ids: Vec<Option<StepId>>,
    /// Steps that start with a file an earlier step puts there for a moment.
    waits: HashSet<usize>,
}

impl Renames {
    fn new(steps: Vec<Step>, groups: &[Range<usize>]) -> Self {
        let mut waits = HashSet::new();
        for group in groups.iter().filter(|group| group.len() > 1) {
            let mut made = HashSet::new();
            for at in group.clone() {
                if steps[at].source().is_some_and(|source| made.contains(source)) {
                    waits.insert(at);
                }
                made.extend(steps[at].target());
            }
        }
        Self { ids: vec![None; steps.len()], steps, waits }
    }

    /// The items of a group, each with its old and new path. A name for a moment is left out.
    fn items(&self, group: Range<usize>) -> Vec<(ItemPath, ItemPath)> {
        let mut items: Vec<(ItemPath, ItemPath)> = Vec::new();
        for at in group {
            let (Some(from), Some(to)) = (self.steps[at].source(), self.steps[at].target()) else { continue };
            match items.iter_mut().find(|(_, now)| self.waits.contains(&at) && now == from) {
                Some((_, now)) => *now = to.to_owned(),
                None => items.push((from.to_owned(), to.to_owned())),
            }
        }
        items
    }
}

impl Worker<'_> {
    pub fn rename_many(&mut self, items: &[NewName]) {
        let (checked, names) = check(&self.operations.archives, items);
        if checked.iter().any(Option::is_some) {
            // One name that does not work stops all, because the user has seen the names together.
            for ((item, name), code) in items.iter().zip(checked) {
                if let Some(code) = code {
                    self.fail(item, Some(&item.with_file_name(name)), code);
                }
            }
            return self.refuse(NAMES_CLASH);
        }
        if items.iter().any(|(item, _)| self.operations.archives.is_inside(item)) {
            if let Err(code) = self.rename_many_packed(items) {
                self.give_up(&items[0].0, None, code);
            }
            return;
        }
        let steps = rename_steps(items, &names);
        if !steps.is_empty() && !self.talk.stopped() && self.begin(OperationKind::Rename) {
            self.run_renames(steps);
        }
    }

    /// Takes many renames back, or does them again. Returns the steps that need a question or a closer look.
    pub fn reverse_renames(
        &mut self,
        direction: Direction,
        operation: OperationId,
        steps: Vec<ReverseStep>,
    ) -> Vec<ReverseStep> {
        let (mut ready, mut others, mut closing) = (Vec::new(), Vec::new(), Vec::new());
        let plain: Vec<Step> = steps.iter().map(|step| step.step.clone()).collect();
        for group in linked(&plain) {
            match self.look_at(&plain[group.clone()]) {
                Look::Ready => ready.extend_from_slice(&steps[group]),
                Look::Single => others.extend_from_slice(&steps[group]),
                Look::Gone(gone) => {
                    for at in group {
                        let is_gone = plain[at].source().is_some_and(|source| gone.contains(source));
                        if is_gone { &mut closing } else { &mut ready }.push(steps[at].clone());
                    }
                }
                Look::Blocked(code) => {
                    let whole = 0..group.len();
                    let group = Renames::new(plain[group].to_vec(), std::slice::from_ref(&whole));
                    for (from, to) in group.items(0..group.steps.len()) {
                        self.fail(&from, Some(&to), code);
                    }
                }
            }
        }
        if !ready.is_empty() {
            let each = ready.iter().filter_map(|step| Some((step.step.source()?.to_owned(), step.clone()))).collect();
            self.journal = Some(Journal::new(operation, Reverses::Each(direction, each)));
            self.run_renames(ready.into_iter().map(|step| step.step).collect());
        }
        // Not looked at again: another item may have such a name by now.
        self.close_gone(direction, operation, closing);
        others
    }

    /// Goes through linked steps in thought, to know whether all of them can run now.
    fn look_at(&self, group: &[Step]) -> Look {
        let mut now: HashMap<&Path, bool> = HashMap::new();
        let mut gone = HashSet::new();
        for step in group {
            let (Some(from), Some(to)) = (step.source(), step.target()) else { return Look::Single };
            let is_there = |path| match now.get(path) {
                Some(is_there) => Ok(*is_there),
                None => look::look(path).map(|found| found.is_some()),
            };
            let (source, target) = match (is_there(from), is_there(to)) {
                (Ok(source), Ok(target)) => (source, target),
                (Err(error), _) | (_, Err(error)) => return Look::Blocked(error.code()),
            };
            let only_capitals = is_same(from, to);
            match (source, target && !only_capitals) {
                (true, false) => {}
                // One alone gets the usual questions.
                _ if group.len() == 1 => return Look::Single,
                (true, true) => return Look::Blocked(OperationError::AlreadyExists.code()),
                (false, _) if !look::drive_is_there(from) => return Look::Blocked(OperationError::DriveGone.code()),
                (false, _) => {
                    gone.insert(from.to_owned());
                    continue;
                }
            }
            now.insert(from, false);
            now.insert(to, true);
        }
        if gone.is_empty() { Look::Ready } else { Look::Gone(gone) }
    }

    /// Runs renames in order. Linked ones happen all or not at all.
    fn run_renames(&mut self, steps: Vec<Step>) {
        let job = Job::start(events::OPERATION_RENAME);
        let done_before = self.summary.done;
        let groups = linked(&steps);
        let mut renames = Renames::new(steps, &groups);
        let first: Vec<usize> = (0..renames.steps.len()).filter(|at| !renames.waits.contains(at)).collect();
        let planned: Vec<Step> = first.iter().map(|at| renames.steps[*at].clone()).collect();
        let Some(ids) = self.plan(&planned) else { return job.failed(self.unsaved()) };
        first.iter().zip(ids).for_each(|(at, id)| renames.ids[*at] = Some(id));

        let mut told = Instant::now();
        let mut done = Vec::new();
        let mut left_out = Vec::new();
        for (count, group) in groups.iter().enumerate() {
            if self.talk.stopped() {
                left_out.extend(group.clone().filter_map(|at| renames.ids[at]));
                continue;
            }
            let result = if group.len() == 1 {
                let result = self.rename_one(&renames.steps[group.start]);
                if result.is_ok() { &mut done } else { &mut left_out }.extend(renames.ids[group.start]);
                result
            } else {
                self.rename_linked(&mut renames, group.clone(), &mut left_out)
            };
            let items = renames.items(group.clone());
            match result {
                Ok(()) => self.summary.done += items.len(),
                Err(code) => {
                    self.summary.failed += items.len();
                    let failure = |(path, to)| Failure { path, to: Some(to), code };
                    self.talk.failed(items.into_iter().map(failure).collect());
                }
            }
            if done.len() >= BATCH {
                self.mark_many(&mut done);
            }
            if told.elapsed() >= TELL_EVERY {
                told = Instant::now();
                self.tell_renamed(count + 1, groups.len());
            }
        }
        self.mark_many(&mut done);
        self.forget(&left_out);
        match self.talk.halted() {
            Some(code) => job.failed(code),
            None if self.talk.cancelled() => {}
            None => job.done(Some((self.summary.done - done_before) as u64)),
        }
    }

    fn tell_renamed(&self, done: usize, total: usize) {
        self.talk.progress(&Progress { items_done: done as u64, items_total: total as u64, ..Progress::default() });
    }

    fn rename_one(&self, step: &Step) -> Result<(), &'static str> {
        let (Some(from), Some(to)) = (step.source(), step.target()) else { return Err("failed") };
        if is_on_server(step) {
            // It says itself when the server is lost.
            let outcomes = self.perform(std::slice::from_ref(step), true, &mut || {});
            return outcomes.first().and_then(|outcome| outcome.failed).map_or(Ok(()), |error| Err(error.code()));
        }
        rename_quickly(from, to).map_err(|error| {
            self.talk.halt_on(error);
            error.code()
        })
    }

    /// Each step is marked at once, because the next one may use the name it leaves.
    fn rename_linked(
        &mut self,
        renames: &mut Renames,
        group: Range<usize>,
        left_out: &mut Vec<StepId>,
    ) -> Result<(), &'static str> {
        let mut finished = Vec::new();
        for at in group.clone() {
            let result = self.save_late(renames, at).and_then(|()| self.rename_one(&renames.steps[at]));
            let Err(code) = result else {
                self.mark_many(&mut renames.ids[at].into_iter().collect());
                finished.push(at);
                continue;
            };
            left_out.extend((at..group.end).filter_map(|at| renames.ids[at]));
            for at in finished.into_iter().rev() {
                let step = &renames.steps[at];
                let (Some(from), Some(to)) = (step.source(), step.target()) else { break };
                // What cannot go back keeps its new name, and undo knows about it.
                if self.rename_one(&Step::Rename { from: to.into(), to: from.into() }).is_err() {
                    break;
                }
                if let Some(id) = renames.ids[at] {
                    let forgotten = self.store(|store| unmark(store, id));
                    self.note_history(forgotten);
                }
            }
            return Err(code);
        }
        Ok(())
    }

    /// Saves a step whose file was not there before. Saved earlier, it would look finished after a crash.
    fn save_late(&mut self, renames: &mut Renames, at: usize) -> Result<(), &'static str> {
        if renames.ids[at].is_none() {
            let ids = self.plan(std::slice::from_ref(&renames.steps[at])).ok_or_else(|| self.unsaved())?;
            renames.ids[at] = ids.first().copied();
        }
        Ok(())
    }

    /// Why the journal did not take a step.
    fn unsaved(&self) -> &'static str {
        self.summary.problem.unwrap_or("failed")
    }

    fn mark_many(&mut self, done: &mut Vec<StepId>) {
        if !done.is_empty() {
            let marked = self.store(|store| mark_renamed(store, done));
            self.note_history(marked);
            done.clear();
        }
    }
}

/// Whether linked steps can run now.
enum Look {
    Ready,
    /// One step alone that needs a closer look.
    Single,
    /// These items do not exist any more. The others can go on.
    Gone(HashSet<ItemPath>),
    Blocked(&'static str),
}

#[cfg(test)]
#[path = "../../tests/unit/operations/rename_many.rs"]
mod tests;
