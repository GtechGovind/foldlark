//! Puts files into an archive that is there already.

use std::path::Path;

use backend_core::{
    items::{ItemKind, ItemPath},
    operations::{
        Step,
        conflicts::{Conflict, Conflicts, Decision},
        names::keep_both_name,
    },
};
use plugin_api::archives::{Added, Changes, Source};

use super::{
    Question, Reply,
    check::{Trouble, unreadable_in},
    look,
    work::{Unit, Worker},
};
use crate::archives::{Contents, Place, Staging, contents, names};

/// What the answers lead to.
#[derive(Default)]
struct Plan {
    changes: Changes,
    /// Chosen items of which something stays outside.
    kept: Vec<ItemPath>,
}

impl Worker<'_> {
    /// With `moving`, the originals go away once they are in the archive.
    pub fn add_to_archive(&mut self, moving: bool, items: Vec<ItemPath>, folder: &Path) {
        if items.is_empty() {
            return;
        }
        if let Err(code) = self.try_add(moving, &items, folder) {
            for item in &items {
                let to = item.file_name().map(|name| folder.join(name));
                self.give_up(item, to.as_deref(), code);
            }
        }
    }

    /// Like [`Self::add_to_archive`], for items that failed before, each with its full new path.
    pub fn add_again(&mut self, moving: bool, items: Vec<(ItemPath, ItemPath)>) {
        let mut folders: Vec<(ItemPath, Vec<ItemPath>)> = Vec::new();
        for (from, to) in items {
            let folder = to.parent().unwrap_or(&to).to_owned();
            match folders.iter_mut().find(|(known, _)| *known == folder) {
                Some((_, items)) => items.push(from),
                None => folders.push((folder, vec![from])),
            }
        }
        for (folder, items) in folders {
            self.add_to_archive(moving, items, &folder);
        }
    }

    fn try_add(&mut self, moving: bool, items: &[ItemPath], folder: &Path) -> Result<(), &'static str> {
        let (place, contents) = self.changeable(folder)?;
        if contents.children(&place.inside).is_none() {
            return Err("not_found");
        }
        // An archive cannot go into itself.
        if items.iter().any(|item| look::is_same_place(item, &place.file) || place.file.starts_with(item)) {
            return Err("into_itself");
        }
        // What comes from an archive is taken out first. The folder is removed at the end of this function.
        let is_packed = self.operations.archives.is_inside(&items[0]);
        let staging: Option<Staging>;
        let real: Vec<ItemPath>;
        if is_packed {
            if moving {
                return Err(crate::archives::READ_ONLY);
            }
            let beside = self.operations.archives.staging(place.file.parent().ok_or("bad_name")?)?;
            real = self.unpack_for_adding(items, &beside)?;
            staging = Some(beside);
        } else {
            if !self.accepts(Trouble { room: None, items: unreadable_in(items, self.talk) }) {
                return Ok(());
            }
            real = items.to_vec();
            staging = None;
        }
        let Some(plan) = self.plan_adding(&place, &contents, &real)? else { return Ok(()) };
        if plan.changes.add.is_empty() {
            return Ok(());
        }
        let before = (self.summary.failed, self.summary.done);
        let left_out = self.change(&place, &plan.changes)?;
        drop(staging);
        self.tell_not_added(&plan.changes.add, &left_out);
        let is_in = self.summary.failed == before.0 && self.summary.done > before.1;
        if moving && is_in {
            self.remove_originals(items, &plan.kept);
        }
        Ok(())
    }

    /// Asks about every name that is taken, before anything is written. `None` when the job was stopped.
    fn plan_adding(
        &mut self,
        place: &Place,
        contents: &Contents,
        items: &[ItemPath],
    ) -> Result<Option<Plan>, &'static str> {
        let mut plan = Plan::default();
        let mut conflicts = Conflicts::new(false);
        let own = |item: &ItemPath| item.file_name().map(|name| name.to_string_lossy().into_owned());
        // Each with its new name, and the chosen item it belongs to.
        let mut waiting: Vec<(ItemPath, String, usize)> = Vec::new();
        for (index, item) in items.iter().enumerate().rev() {
            waiting.push((item.clone(), contents::inside(&place.inside, &own(item).ok_or("bad_name")?), index));
        }
        while let Some((from, to, index)) = waiting.pop() {
            if self.talk.stopped() {
                return Ok(None);
            }
            let incoming = look::look(&from).map_err(|reason| reason.code())?.ok_or("not_found")?;
            let taken = |name: &str| {
                contents.item(name).is_some()
                    || plan.changes.add.iter().any(|added| added.to.to_lowercase() == name.to_lowercase())
            };
            let Some(existing) = contents.stamp(&to) else {
                let to = if taken(&to) { free_name(&to, incoming.kind, &taken) } else { to };
                plan.changes.add.push(Added { from: Source::Disk(from), to });
                continue;
            };
            let conflict = Conflict { from, to: names::join(&place.shown, &to), incoming, existing };
            let decision = match conflicts.found(conflict.clone(), false) {
                Some(decision) => decision,
                None => match self.ask_conflict(&mut conflicts)? {
                    Some(decision) => decision,
                    None => return Ok(None),
                },
            };
            let from = conflict.from;
            match decision {
                Decision::Merge => {
                    for name in look::children(&from).map_err(|reason| reason.code())?.into_iter().rev() {
                        let inside = contents::inside(&to, &name.to_string_lossy());
                        waiting.push((from.join(&name), inside, index));
                    }
                }
                Decision::Replace => {
                    // The names in the archive may differ in their capital letters.
                    plan.changes.remove.push(to.clone());
                    plan.changes.add.push(Added { from: Source::Disk(from), to });
                }
                Decision::KeepBoth => {
                    let to = free_name(&to, incoming.kind, &taken);
                    plan.changes.add.push(Added { from: Source::Disk(from), to });
                }
                Decision::Skip | Decision::SkipIdentical => {
                    self.summary.skipped += 1;
                    plan.kept.push(items[index].clone());
                }
            }
        }
        Ok(Some(plan))
    }

    fn ask_conflict(&mut self, conflicts: &mut Conflicts) -> Result<Option<Decision>, &'static str> {
        let Some(conflict) = conflicts.question().cloned() else { return Err("failed") };
        let for_good = !(self.operations.has_bin)(&conflict.to);
        match self.ask(Question::Conflict { conflict, waiting: 1, for_good }) {
            Some(Reply::Conflict { answer, same_for_the_rest }) => {
                let decided = conflicts.answer(answer, same_for_the_rest);
                Ok(decided.into_iter().next().map(|(_, decision)| decision))
            }
            _ => Ok(None),
        }
    }

    /// Part of the same operation, so one undo brings back both the archive and these.
    fn remove_originals(&mut self, items: &[ItemPath], kept: &[ItemPath]) {
        let unit = |path: &ItemPath| {
            let path = path.clone();
            let step = if (self.operations.has_bin)(&path) {
                Step::Recycle { path: path.clone() }
            } else {
                Step::Delete { path: path.clone() }
            };
            Unit { from: path, to: None, steps: vec![step] }
        };
        let units: Vec<Unit> = items.iter().filter(|item| !kept.contains(item)).map(unit).collect();
        let done = self.summary.done;
        self.run_units(&units, &mut || {});
        // The archive and its files are one thing that was done.
        self.summary.done = done;
    }
}

/// `name` with a number, in the same folder.
fn free_name(name: &str, kind: ItemKind, taken: &dyn Fn(&str) -> bool) -> String {
    let (folder, own) = contents::split(name);
    let is_taken = |own: &str| taken(&contents::inside(folder, own));
    contents::inside(folder, &keep_both_name(own, kind, &is_taken))
}
