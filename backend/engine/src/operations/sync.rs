//! Carries out a sync plan. Each file is looked at once more first, and one that changed since is left alone.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    operations::{
        Stamp, Step,
        compare::{Side, is_unchanged},
        journal::OperationKind,
        names::keep_both_name,
        sync::{Action, Change},
    },
    store::sync::Folders,
};

use super::{
    look,
    work::{Unit, Worker},
};
use crate::{
    Cancel,
    sync::{KEPT, Sync, folders},
    trees,
};

/// After this many files a round is complete, so Stop comes quickly and nothing is half done.
const ROUND: usize = 64;
/// It does not look the way it did in the plan.
const CHANGED: &str = "changed";

impl Worker<'_> {
    pub fn sync(&mut self, places: &Folders, changes: &[Change]) {
        let job = Job::start(events::SYNC_RUN);
        // Another drive may have come to this letter since the user saw the plan.
        if folders(&places.left.0, &places.right.0) != *places
            || ![&places.left.0, &places.right.0].into_iter().all(|folder| is_folder(folder))
        {
            job.failed("drive_gone");
            self.summary.problem = Some("drive_gone");
            return;
        }
        let sources: Vec<_> = changes
            .iter()
            .filter_map(|change| match change.action {
                Action::Copy(to) | Action::Replace(to) if !is(change.on(to.other()), ItemKind::Folder) => {
                    Some(top(places, to.other()).join(&change.path))
                }
                _ => None,
            })
            .collect();
        if !self.may_download(&sources, None) {
            return;
        }
        if changes.iter().any(|change| change.follows().is_some()) && self.begin(OperationKind::Sync) {
            self.make_synced_folders(places, changes);
            self.bring_files(places, changes);
            self.retire(places, changes);
        }
        if self.talk.halted().is_none() {
            // Also after a stop: what was done is done. The next look is right without it, but asks more.
            let saved = Sync::new(&self.operations.shared).remember(places, &Cancel::default());
            self.note_history(saved);
        }
        match self.summary.problem.or(self.talk.halted()) {
            _ if self.talk.cancelled() => {}
            Some(code) => job.failed(code),
            None => job.done(Some(self.summary.done as u64)),
        }
    }

    fn make_synced_folders(&mut self, places: &Folders, changes: &[Change]) {
        let new = changes.iter().filter_map(|change| match change.action {
            Action::Copy(to) if is(change.on(to.other()), ItemKind::Folder) => Some(top(places, to).join(&change.path)),
            _ => None,
        });
        // Only what is not there yet: the plan may run a second time after a stop.
        let units: Vec<Unit> = new
            .filter(|path| !is_folder(path))
            .map(|path| Unit {
                steps: vec![Step::New { path: path.clone(), kind: ItemKind::Folder }],
                from: path,
                to: None,
            })
            .collect();
        if !units.is_empty() {
            self.run_units(&units, &mut || {});
        }
    }

    fn bring_files(&mut self, places: &Folders, changes: &[Change]) {
        let files: Vec<(&Change, Side)> = changes
            .iter()
            .filter_map(|change| match change.action {
                Action::Copy(to) | Action::Replace(to) if !is(change.on(to.other()), ItemKind::Folder) => {
                    Some((change, to))
                }
                _ => None,
            })
            .collect();
        for round in files.chunks(ROUND) {
            if self.talk.stopped() {
                return;
            }
            let (mut units, mut claimed) = (Vec::new(), HashSet::new());
            for (change, to) in round {
                match self.bring_one(places, change, *to, &mut claimed) {
                    Ok(unit) => units.push(unit),
                    Err(code) => {
                        let (from, target) = (top(places, to.other()).join(&change.path), top(places, *to));
                        self.fail(&from, Some(&target.join(&change.path)), code);
                    }
                }
            }
            if !units.is_empty() && !self.run_units(&units, &mut || {}) {
                return;
            }
        }
    }

    /// The new file comes first under another name. Only when it is complete does the old one go.
    fn bring_one(
        &mut self,
        places: &Folders,
        change: &Change,
        to: Side,
        claimed: &mut HashSet<ItemPath>,
    ) -> Result<Unit, &'static str> {
        let from = top(places, to.other()).join(&change.path);
        let target = top(places, to).join(&change.path);
        if !looks_like(&from, change.on(to.other()))? || !looks_like(&target, change.on(to))? {
            return Err(CHANGED);
        }
        let mut steps = Vec::new();
        match change.on(to) {
            None => steps.push(Step::Copy { from: from.clone(), to: target.clone(), replace: false }),
            // Never a whole folder for one file.
            Some(old) if old.kind == ItemKind::Folder => return Err(CHANGED),
            Some(_) => {
                let beside = free_name(&target, claimed);
                steps.push(Step::Copy { from: from.clone(), to: beside.clone(), replace: false });
                steps.push(self.put_away(top(places, to), &target, claimed)?);
                steps.push(Step::Rename { from: beside, to: target.clone() });
            }
        }
        Ok(Unit { from, to: Some(target), steps })
    }

    /// To the Recycle Bin, or into a folder for such files where there is no bin.
    fn put_away(&mut self, top: &Path, path: &Path, claimed: &mut HashSet<ItemPath>) -> Result<Step, &'static str> {
        if (self.operations.has_bin)(path) {
            return Ok(Step::Recycle { path: path.to_owned() });
        }
        let kept = top.join(KEPT);
        if !is_folder(&kept) {
            let make = Unit {
                from: kept.clone(),
                to: None,
                steps: vec![Step::New { path: kept.clone(), kind: ItemKind::Folder }],
            };
            let failed = self.summary.failed;
            if !self.run_units(&[make], &mut || {}) || self.summary.failed > failed {
                return Err("failed");
            }
            // The user did not ask for this folder, so it does not count.
            self.summary.done -= 1;
        }
        let to = free_name(&kept.join(path.file_name().unwrap_or_default()), claimed);
        Ok(Step::Move { from: path.to_owned(), to, replace: false })
    }

    /// Deletes what the other side does not have any more. A folder goes as a whole, with exactly what the plan says.
    fn retire(&mut self, places: &Folders, changes: &[Change]) {
        let mut last: Option<(Side, ItemPath)> = None;
        for change in changes {
            let Action::Delete(side) = change.action else { continue };
            if last.as_ref().is_some_and(|(other, top)| *other == side && change.path.starts_with(top)) {
                continue;
            }
            if self.talk.stopped() {
                return;
            }
            let top = top(places, side);
            let path = top.join(&change.path);
            match looks_like(&path, change.on(side)) {
                Ok(true) if is(change.on(side), ItemKind::File) || self.is_all_planned(top, change, side, changes) => {}
                Ok(_) => {
                    self.fail(&path, None, CHANGED);
                    last = Some((side, change.path.clone()));
                    continue;
                }
                Err(code) => {
                    self.fail(&path, None, code);
                    continue;
                }
            }
            last = Some((side, change.path.clone()));
            match self.put_away(top, &path, &mut HashSet::new()) {
                Ok(step) => {
                    if !self.run_units(&[Unit { from: path, to: None, steps: vec![step] }], &mut || {}) {
                        return;
                    }
                }
                Err(code) => self.fail(&path, None, code),
            }
        }
    }

    /// Whether the folder holds nothing but what the user has seen in the plan.
    fn is_all_planned(&self, top: &Path, folder: &Change, side: Side, changes: &[Change]) -> bool {
        let Ok(Some(tree)) = trees::read(&top.join(&folder.path), &[], &Cancel::default(), &mut |_| {}) else {
            return false;
        };
        let inside = changes.iter().filter(|change| change.path.starts_with(&folder.path));
        let planned: HashMap<&Path, Option<Stamp>> = inside
            .filter(|change| change.action == Action::Delete(side))
            .map(|change| (change.path.as_path(), change.on(side)))
            .collect();
        tree.unknown.is_empty()
            && tree.entries.iter().all(|entry| {
                let path = folder.path.join(&entry.path);
                matches!(planned.get(path.as_path()), Some(Some(stamp)) if is_unchanged(stamp, &entry.stamp))
            })
    }
}

fn top(places: &Folders, side: Side) -> &Path {
    match side {
        Side::Left => &places.left.0,
        Side::Right => &places.right.0,
    }
}

fn is(stamp: Option<Stamp>, kind: ItemKind) -> bool {
    stamp.is_some_and(|stamp| stamp.kind == kind)
}

fn is_folder(path: &Path) -> bool {
    is(look::look(path).ok().flatten(), ItemKind::Folder)
}

/// Whether `path` is still as the plan says, also when that is "nothing there".
fn looks_like(path: &Path, planned: Option<Stamp>) -> Result<bool, &'static str> {
    let now = look::look(path).map_err(|error| error.code())?;
    Ok(match (now, planned) {
        (Some(now), Some(planned)) => is_unchanged(&now, &planned),
        (now, planned) => now.is_none() && planned.is_none(),
    })
}

/// `path`, or one like it that nobody has and that was not given away in this round.
fn free_name(path: &Path, claimed: &mut HashSet<ItemPath>) -> ItemPath {
    let key = |path: &Path| ItemPath::from(path.to_string_lossy().to_lowercase());
    let taken = |name: &str| {
        let path = path.with_file_name(name);
        claimed.contains(&key(&path)) || look::look(&path) != Ok(None)
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = if taken(&name) { keep_both_name(&name, ItemKind::File, &taken) } else { name.into_owned() };
    let free = path.with_file_name(name);
    claimed.insert(key(&free));
    free
}
