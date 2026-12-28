//! What folders hold in all and what changed on the drives, both from the index.

use std::{collections::HashMap, io, path::Path, sync::Arc, time::SystemTime};

use backend_core::logs::{Job, events};

pub use backend_index::{Changed, Changes, Note, Total, What};

use crate::{Cancel, Running, search::Search};

/// More changes than anyone reads. A shorter time finds the rest.
const MOST_CHANGES: usize = 1000;

/// The totals of the folders in one folder, by name. A folder that is missing has none yet.
pub type FolderSizes = Arc<HashMap<String, Total>>;

/// Sends the totals of the folders inside `folder`, and again when they changed, until `cancel` or until
/// `send` returns false. Sleeps while nothing changes. Without the index nothing is sent.
pub fn follow(search: &Search, folder: &Path, cancel: &Cancel, send: &dyn Fn(FolderSizes) -> bool) {
    let mut last = FolderSizes::default();
    // The first time only. Later ones would fill the log.
    let mut job = Some(Job::start(events::INDEX_SIZES));
    search.follow_news(cancel, &mut || {
        let Some(sizes) = search.folder_sizes(folder, &|| cancel.is_stopped()) else { return false };
        if let Some(job) = job.take() {
            job.done(Some(sizes.len() as u64));
        }
        let is_new = sizes != last;
        last = sizes.clone();
        !is_new || send(sizes)
    });
}

impl Search {
    /// What came, went or got a new name since `since`, the newest first.
    /// Sends the list again whenever there is something new. The error is a short code.
    pub fn changes(&self, since: SystemTime) -> io::Result<Running<Result<Changes, &'static str>>> {
        let search = self.clone();
        Running::start("changes", move |events, cancel| {
            let mut last = None;
            search.follow_news(cancel, &mut || {
                let changes = match search.session() {
                    Some(session) => Ok(session.index.changes(since, MOST_CHANGES)),
                    None => Err("index_is_off"),
                };
                let is_new = last.as_ref() != Some(&changes);
                last = Some(changes.clone());
                !is_new || events.send(changes)
            });
        })
    }

    /// `None` when `stopped` said so.
    fn folder_sizes(&self, folder: &Path, stopped: &dyn Fn() -> bool) -> Option<FolderSizes> {
        let Some(session) = self.session() else { return Some(FolderSizes::default()) };
        let sizes = session.index.folder_sizes(folder, stopped)?;
        Some(Arc::new(sizes.into_iter().map(|(name, total)| (name.to_string_lossy().into_owned(), total)).collect()))
    }
}

#[cfg(test)]
#[path = "../tests/unit/sizes.rs"]
mod tests;
