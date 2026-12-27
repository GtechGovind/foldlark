//! Deletes files that are there a second time. Nothing goes before it was compared with a file that stays.

use std::{collections::HashSet, fs::File, path::Path};

use backend_core::{
    items::{ItemKind, ItemPath},
    operations::{Stamp, journal::OperationKind},
};
use backend_system::{
    folders::identify,
    operations::{OperationError, Progress, hold},
};

use super::{look, work::Worker};

/// The file is not the same any more, so it stays.
const CHANGED: &str = "not_same";

impl Worker<'_> {
    /// Each pair is one that stays, and those that go.
    pub fn delete_copies(&mut self, copies: Vec<(ItemPath, Vec<ItemPath>)>, forever: bool) {
        let all: Vec<ItemPath> = copies.iter().flat_map(|(_, gone)| gone.iter().cloned()).collect();
        let Some(to_bin) = self.may_delete(&all, forever, true) else { return };
        let mut to_bin = to_bin.into_iter();
        let goes: HashSet<&ItemPath> = all.iter().collect();
        let mut progress = Progress { items_total: all.len() as u64, ..Progress::default() };
        // While they are held, nobody can change or delete the files that stay.
        let mut held: Vec<File> = Vec::new();
        let mut same: Vec<(ItemPath, bool, Stamp)> = Vec::new();
        for (stays, gone) in &copies {
            let stays_held = hold(stays);
            for path in gone {
                let Some(to_bin) = to_bin.next() else { return };
                if self.talk.stopped() {
                    return;
                }
                let checked = match &stays_held {
                    // Whoever asks must not send away what should stay.
                    Ok(_) if goes.contains(stays) => Err(CHANGED),
                    Ok(_) => self.check_same(stays, path),
                    Err(OperationError::NotFound) => Err(CHANGED),
                    Err(error) => Err(error.code()),
                };
                match checked {
                    Ok(stamp) => same.push((path.clone(), to_bin, stamp)),
                    Err(_) if self.talk.stopped() => return,
                    Err(code) => self.fail(path, None, code),
                }
                progress.items_done += 1;
                self.talk.progress(&progress);
            }
            held.extend(stays_held);
        }
        // Comparing many large files takes time. One that was changed meanwhile stays too.
        let (same, changed): (Vec<_>, Vec<_>) =
            same.into_iter().partition(|(path, _, stamp)| look::look(path) == Ok(Some(*stamp)));
        for (path, ..) in changed {
            self.fail(&path, None, CHANGED);
        }
        if !same.is_empty() && self.begin(OperationKind::Delete) {
            let (items, to_bin) = same.into_iter().map(|(path, to_bin, _)| (path, to_bin)).unzip();
            self.delete_all(items, to_bin);
        }
        drop(held);
    }

    /// How `path` looks, when it is another file than `stays` with the same bytes.
    fn check_same(&self, stays: &Path, path: &Path) -> Result<Stamp, &'static str> {
        let stamp = match look::look(path) {
            Ok(Some(stamp)) if stamp.kind == ItemKind::File => stamp,
            Ok(_) => return Err(CHANGED),
            Err(error) => return Err(error.code()),
        };
        let known = |path| identify(path).map_err(|error| error.code());
        let (one, other) = (known(stays)?, known(path)?);
        // Two names of one file, such as a hard link, or one place written in two ways.
        let is_one = one.identity.is_some() && one.identity == other.identity || look::is_same_place(stays, path);
        if is_one || !look::is_identical(stays, path, &|| self.talk.stopped()) { Err(CHANGED) } else { Ok(stamp) }
    }
}
