//! What folders hold in all and what changed on the drives, both from the index.

use std::{
    collections::HashMap,
    io,
    path::Path,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use backend_core::logs::{Job, events};
use backend_system::signal::wait_any;

pub use backend_index::{Changed, Changes, Note, Total, What};

use crate::{Cancel, Running, search::Search};

/// More changes than anyone reads. A shorter time finds the rest.
const MOST_CHANGES: usize = 1000;

/// Totals are added up again at most this often...
const REST: Duration = Duration::from_secs(2);
/// ...and for a large drive less often, so that it never takes more than one part in this many of the time.
const SHARE: u32 = 100;

/// The totals of the folders in one folder, by name. A folder that is missing has none yet.
pub type FolderSizes = Arc<HashMap<String, Total>>;

/// Sends the totals of the folders inside `folder`, and again when they changed, until `cancel` or until
/// `send` returns false. Sleeps while nothing changes. Without the index nothing is sent.
pub fn follow(search: &Search, folder: &Path, cancel: &Cancel, send: &dyn Fn(FolderSizes) -> bool) {
    let Ok(stop) = cancel.signal() else { return };
    let mut last = FolderSizes::default();
    // The first time only. Later ones would fill the log.
    let mut job = Some(Job::start(events::INDEX_SIZES));
    loop {
        // Before the look, so that nothing falls between the two.
        let Ok(next) = search.news() else { return };
        let started = Instant::now();
        let Some(sizes) = search.folder_sizes(folder, &|| cancel.is_stopped()) else { return };
        if let Some(job) = job.take() {
            job.done(Some(sizes.len() as u64));
        }
        if sizes != last {
            last = sizes.clone();
            if !send(sizes) {
                return;
            }
        }
        let rest = (started.elapsed() * SHARE).max(REST);
        if wait_any(&[stop.handle(), next.handle()], None) == Some(0) || stop.wait(rest) {
            return;
        }
    }
}

impl Search {
    /// What came, went or got a new name since `since`, the newest first.
    /// Sends the list again whenever there is something new. The error is a short code.
    pub fn changes(&self, since: SystemTime) -> io::Result<Running<Result<Changes, &'static str>>> {
        let search = self.clone();
        Running::start("changes", move |events, cancel| {
            let Ok(stop) = cancel.signal() else { return };
            let mut last = None;
            loop {
                let Ok(next) = search.news() else { return };
                let changes = match search.session() {
                    Some(session) => Ok(session.index.changes(since, MOST_CHANGES)),
                    None => Err("index_is_off"),
                };
                if last.as_ref() != Some(&changes) {
                    last = Some(changes.clone());
                    if !events.send(changes) {
                        return;
                    }
                }
                if wait_any(&[stop.handle(), next.handle()], None) == Some(0) || stop.wait(REST) {
                    return;
                }
            }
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
