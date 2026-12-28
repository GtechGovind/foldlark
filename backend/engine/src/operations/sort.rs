//! Moves files to the folders that rules chose. Nobody is asked: when a name is taken, the file gets a number.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    operations::{Step, journal::OperationKind, names::keep_both_name},
};
use backend_system::operations::OperationError;

use super::{
    look,
    transfer::{Mode, Transfers},
    work::Worker,
};

impl Worker<'_> {
    /// Each file with its full new path. Folders that are missing are made, and undo takes them away too.
    pub fn sort(&mut self, files: Vec<(ItemPath, ItemPath)>) {
        if !self.begin(OperationKind::Move) {
            return;
        }
        let job = Job::start(events::RULES_RUN);
        let folders: BTreeSet<&Path> = files.iter().filter_map(|(_, to)| to.parent()).collect();
        let mut missing = HashMap::new();
        for folder in folders {
            if let Err(code) =
                self.operations.why_not_on_disk(folder).map_or(Ok(()), Err).and_then(|()| self.make_missing(folder))
            {
                missing.insert(folder, code);
            }
        }
        // Each file on its own, so that everyone who asked for it knows that it did not move.
        for (from, to) in &files {
            if let Some(code) = to.parent().and_then(|folder| missing.get(folder)) {
                self.fail(from, Some(to), code);
            }
        }
        let missing: HashSet<PathBuf> = missing.into_keys().map(Path::to_owned).collect();
        let mut claimed = HashSet::new();
        let named = files.into_iter().filter(|(_, to)| to.parent().is_some_and(|folder| !missing.contains(folder)));
        let named = named.map(|(from, to)| {
            let taken = |name: &str| {
                let path = to.with_file_name(name);
                claimed.contains(&path.to_string_lossy().to_lowercase()) || !matches!(look::look(&path), Ok(None))
            };
            let name = to.file_name().unwrap_or_default().to_string_lossy();
            let free = if taken(&name) {
                to.with_file_name(keep_both_name(&name, ItemKind::File, &taken))
            } else {
                to.clone()
            };
            claimed.insert(free.to_string_lossy().to_lowercase());
            (from, free)
        });
        let files = named.collect();
        Transfers::new(Mode::Move).run(self, files);
        if self.talk.cancelled() {
            // Ends the job as stopped.
            return drop(job);
        }
        match self.summary.done {
            0 if self.summary.failed > 0 => job.failed("nothing_moved"),
            done => job.done(Some(done as u64)),
        }
    }

    fn make_missing(&mut self, folder: &Path) -> Result<(), &'static str> {
        let reason = |error: OperationError| error.code();
        match look::look(folder).map_err(reason)? {
            Some(there) if there.kind == ItemKind::Folder => return Ok(()),
            // A file has this name.
            Some(_) => return Err("name_taken"),
            None => {}
        }
        // The drive itself cannot be made.
        self.make_missing(folder.parent().ok_or("drive_gone")?)?;
        let step = Step::New { path: folder.to_owned(), kind: ItemKind::Folder };
        let ids = self.plan(std::slice::from_ref(&step)).ok_or("failed")?;
        if let Err(error) = fs::create_dir(folder) {
            self.forget(&ids);
            return Err(reason(error.into()));
        }
        self.mark(ids[0], &step, None);
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/sort.rs"]
mod tests;
