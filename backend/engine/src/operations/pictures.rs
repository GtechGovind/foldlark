//! Changes many pictures at once, into new files or in the place of the old ones.

use std::path::{Path, PathBuf};

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    operations::{Step, journal::OperationKind, names::keep_both_name, pictures::PictureChange},
};
use backend_system::{
    media::{MediaError, convert_picture},
    operations,
};

use crate::marked::to_mark;

use super::{
    look,
    save::write_new,
    work::{Unit, Worker},
};

const NO_BIN: &str = "no_recycle_bin";

impl Worker<'_> {
    /// With `replace`, the old files go to the Recycle Bin once the new ones are complete.
    pub fn change_pictures(&mut self, items: &[ItemPath], change: &PictureChange, replace: bool) {
        if !self.begin(OperationKind::New) {
            return;
        }
        let job = Job::start(events::BATCH_RUN);
        let mut now = operations::Progress { items_total: items.len() as u64, ..Default::default() };
        for item in items {
            if self.talk.stopped() {
                break;
            }
            self.talk.progress(&now);
            if let Err(code) = self.change_picture(item, change, replace) {
                self.fail(item, None, code);
            }
            now.items_done += 1;
        }
        self.talk.progress(&now);
        if self.talk.stopped() {
            // Ends the job as stopped.
            return drop(job);
        }
        match self.summary.done + self.summary.identical {
            0 => job.failed("nothing_changed"),
            done => job.done(Some(done as u64)),
        }
    }

    fn change_picture(&mut self, item: &Path, change: &PictureChange, replace: bool) -> Result<(), &'static str> {
        if replace && !self.has_bin(item) {
            // The old picture could not come back.
            return Err(NO_BIN);
        }
        let new = match convert_picture(item, change, &|| self.talk.stopped()) {
            Ok(Some(new)) => new,
            Ok(None) => {
                self.summary.identical += 1;
                return Ok(());
            }
            Err(_) if self.talk.stopped() => return Ok(()),
            // The code alone means the database of the app.
            Err(MediaError::Damaged) => return Err("damaged_picture"),
            Err(error) => return Err(error.code()),
        };
        let wanted = match change.format {
            Some(format) => with_ending(item, format.ending()),
            None => item.to_owned(),
        };
        let path = free(&wanted);
        let step = Step::New { path: path.clone(), kind: ItemKind::File };
        // The reason is in the summary already.
        let Some(ids) = self.plan(std::slice::from_ref(&step)) else { return Ok(()) };
        if let Err(error) = write_new(&path, &new) {
            self.forget(&ids);
            self.talk.halt_on(error);
            return Err(error.code());
        }
        self.mark(ids[0], &step, None);
        if !replace {
            self.summary.done += 1;
            self.summary.made.get_or_insert(path);
            return Ok(());
        }
        // The old one takes its tags and its note along into the bin, for when it comes back.
        if let Some(new) = to_mark(vec![path.clone()]).ok().and_then(|mut items| items.pop()) {
            // A failure is logged by the store.
            let _ = self.store(|store| Ok(store.copy_marks(item, &new)?));
        }
        // Only now that the new one is complete. It takes the name, unless another file has it.
        let mut steps = vec![Step::Recycle { path: item.to_owned() }];
        if wanted != path && (wanted == item || free(&wanted) == wanted) {
            steps.push(Step::Rename { from: path, to: wanted });
        }
        self.run_units(&[Unit { from: item.to_owned(), to: None, steps }], &mut || {});
        Ok(())
    }
}

fn with_ending(item: &Path, ending: &str) -> PathBuf {
    let has_it = item.extension().and_then(|now| now.to_str()).is_some_and(|now| {
        // Both endings are in use for these two.
        now.eq_ignore_ascii_case(ending)
            || (ending, now.to_ascii_lowercase().as_str()) == ("jpg", "jpeg")
            || (ending, now.to_ascii_lowercase().as_str()) == ("tif", "tiff")
    });
    if has_it { item.to_owned() } else { item.with_extension(ending) }
}

/// This path, or one with a number when it is taken.
fn free(path: &Path) -> PathBuf {
    let taken = |name: &str| !matches!(look::look(&path.with_file_name(name)), Ok(None));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if taken(&name) { path.with_file_name(keep_both_name(&name, ItemKind::File, &taken)) } else { path.to_owned() }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/pictures.rs"]
mod tests;
