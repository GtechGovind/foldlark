//! Reads archives without changing anything: tests them, and takes items out for a while.

use std::{collections::HashMap, path::Path};

use backend_core::{items::ItemPath, logs::events};
use plugin_api::archives::{Part, Question as Ask};

use super::{Failure, work::Worker};
use crate::archives::{Fetch, contents, names};

impl Worker<'_> {
    /// Reads whole archives. Each damaged file in them is a failure.
    pub fn test_archives(&mut self, items: &[ItemPath]) {
        self.summary.tested = Some(0);
        for archive in items {
            if self.talk.stopped() {
                return;
            }
            let place = self.operations.archives.locate(archive, true, &|| self.talk.stopped());
            let tested = place.and_then(|place| {
                let question = |password, _| Ask::Test { archive: place.file.clone(), password };
                let tested = self.ask_plugin(events::ARCHIVE_TEST, &place, &question, &|| Ok(()))?;
                Ok((place, tested))
            });
            match tested {
                Err(code) => self.give_up(archive, None, code),
                Ok((place, (done, left_out))) => {
                    self.summary.done += 1;
                    self.summary.tested = self.summary.tested.map(|files| files + done.files);
                    self.summary.failed += left_out.len();
                    let failure =
                        |(name, code): (String, _)| Failure { path: names::join(&place.shown, &name), to: None, code };
                    self.talk.failed(left_out.into_iter().map(failure).collect());
                }
            }
        }
    }

    /// Takes items out for a while. All or none: a part of them would be opened or dropped as if it were all.
    pub fn fetch(&mut self, items: &[ItemPath], read_only: bool) {
        let mut groups: HashMap<&Path, Vec<&ItemPath>> = HashMap::new();
        for item in items {
            groups.entry(item.parent().unwrap_or(item)).or_default().push(item);
        }
        let mut found: HashMap<&ItemPath, ItemPath> = HashMap::new();
        for (folder, group) in groups {
            match self.fetch_group(folder, &group, read_only) {
                Ok(files) => found.extend(group.into_iter().zip(files)),
                Err(code) => return self.give_up(group[0], None, code),
            }
        }
        self.summary.done = found.len();
        self.summary.fetched = items.iter().filter_map(|item| found.get(item).cloned()).collect();
    }

    fn fetch_group(
        &mut self,
        folder: &Path,
        items: &[&ItemPath],
        read_only: bool,
    ) -> Result<Vec<ItemPath>, &'static str> {
        let place = self.operations.archives.locate(folder, true, &|| self.talk.stopped())?;
        let own = |item: &&ItemPath| item.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let names: Vec<_> = items.iter().map(|item| contents::inside(&place.inside, &own(item))).collect();
        let mut how = Fetch { read_only, allow_large: false };
        loop {
            let (archives, hold) = (&self.operations.archives, self.hold(false));
            let result = archives.fetch(&place, &names, how, &|| hold.wish(), &mut |part| {
                if let Part::Progress(now) = part {
                    self.tell_progress(now);
                }
            });
            drop(hold);
            match result {
                Err(code) => self.clear_the_way(&place, code, &mut how.allow_large)?,
                files => return files,
            }
        }
    }
}
