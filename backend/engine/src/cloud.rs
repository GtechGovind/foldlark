//! Files of cloud services: where they are, and where the user wants them.

use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use backend_core::logs::{Job, events};
use backend_core::navigation::is_remote;
pub use backend_core::operations::download::Download;
pub use backend_system::network::{CloudState, Keep};
use backend_system::network::{cloud_states, downloads, is_cloud_folder, keep};

use crate::Running;

/// While files are on their way, they are asked again this often.
const AGAIN: Duration = Duration::from_secs(2);

/// What cloud services say about files. Nothing here downloads one.
#[derive(Clone, Copy)]
pub struct Cloud;

/// What reading `items` would download. With `to`, they move there.
pub(crate) fn weigh(items: &[PathBuf], to: Option<&Path>, stopped: &dyn Fn() -> bool) -> Download {
    let job = Job::start(events::CLOUD_GUARD);
    // Files on servers are fetched anyway, and what is in archives is on this PC.
    let here: Vec<PathBuf> = items.iter().filter(|item| !is_remote(item)).cloned().collect();
    let download = downloads(&here, to.filter(|to| !is_remote(to)), stopped);
    if stopped() {
        // Dropping the job logs that it was cancelled.
        return download;
    }
    match download.is_partial {
        true => job.failed("size_unknown"),
        false => job.done(Some(download.files)),
    }
    download
}

/// What the services said to a wish of the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    pub done: usize,
    /// The service refused these, or they are gone.
    pub failed: usize,
}

impl Cloud {
    /// Sends the state of each of `names` in `folder`, and again while some are on their way. Sends nothing when no
    /// cloud service keeps this folder in step.
    pub fn states(&self, folder: PathBuf, names: Vec<String>) -> io::Result<Running<Vec<(String, CloudState)>>> {
        Running::start("cloud states", move |events, cancel| {
            let Ok(stop) = cancel.signal() else { return };
            if !is_cloud_folder(&folder) {
                return;
            }
            let mut before = Vec::new();
            loop {
                let (mut job, mut states) = (before.is_empty().then(|| Job::start(events::CLOUD_STATE)), Vec::new());
                let result = cloud_states(&folder, &names, &|| cancel.is_stopped(), &mut |at, state| {
                    states.push((names[at].clone(), state));
                });
                if cancel.is_stopped() {
                    return;
                }
                match (result, job.take()) {
                    (Ok(()), Some(job)) => job.done(Some(states.len() as u64)),
                    (Ok(()), None) => {}
                    (Err(error), job) => return job.into_iter().for_each(|job| job.failed(error.code())),
                }
                let is_moving = states.iter().any(|(_, state)| *state == CloudState::Syncing);
                if states != before && !events.send(states.clone()) {
                    return;
                }
                before = states;
                if !is_moving || stop.wait(AGAIN) {
                    return;
                }
            }
        })
    }

    /// Sends what reading `paths` would download, when that is so much that the user should be asked. Otherwise it ends
    /// without a word.
    pub fn guard(&self, paths: Vec<PathBuf>) -> io::Result<Running<Download>> {
        Running::start("cloud guard", move |events, cancel| {
            let download = weigh(&paths, None, &|| cancel.is_stopped());
            if !cancel.is_stopped() && download.must_ask() {
                events.send(download);
            }
        })
    }

    /// Asks the services to keep files and whole folders on this PC, or only online. They do it by themselves
    /// afterwards, and [`Self::states`] tells how far they are.
    pub fn keep(&self, paths: Vec<PathBuf>, how: Keep) -> io::Result<Running<Kept>> {
        Running::start("cloud keep", move |events, cancel| {
            let job = Job::start(events::CLOUD_KEEP);
            let mut kept = Kept { done: 0, failed: 0 };
            let mut reason = None;
            for path in &paths {
                if cancel.is_stopped() {
                    // Dropping the job logs that it was cancelled.
                    return;
                }
                match keep(path, how) {
                    Ok(()) => kept.done += 1,
                    Err(error) => {
                        kept.failed += 1;
                        reason = Some(error.code());
                    }
                }
            }
            match reason {
                Some(code) => job.failed(code),
                None => job.done(Some(kept.done as u64)),
            }
            events.send(kept);
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/cloud.rs"]
mod tests;
