//! What fills a drive, and the folders with nothing in them, both from the index.

use std::{
    env, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use backend_core::{
    logs::{Job, events},
    operations::danger::{DeleteRequest, check_delete},
};
use backend_system::signal::wait_any;

pub use backend_index::{Part, Space};

use crate::{
    Running,
    operations::look::{only_folders, protected_places},
    search::Search,
};

/// Smaller parts could not be seen on a map, and nobody reads longer lists.
const MOST_PARTS: usize = 60;
const MOST_EMPTY: usize = 500;
/// The map is made again at most this often...
const REST: Duration = Duration::from_secs(2);
/// ...and for a large drive less often, so that it never takes more than one part in this many of the time.
const SHARE: u32 = 100;

/// Folders that hold no file at any depth, not even a hidden one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Empty {
    pub folders: Vec<PathBuf>,
    /// There are more than the ones here.
    pub has_more: bool,
}

impl Search {
    /// Sends what fills `folder`, and again when that changed. The error is a short code.
    pub fn space(&self, folder: PathBuf) -> io::Result<Running<Result<Space, &'static str>>> {
        let search = self.clone();
        Running::start("space", move |events, cancel| {
            let Ok(stop) = cancel.signal() else { return };
            let mut job = Some(Job::start(events::SPACE_MAP));
            let mut last = None;
            loop {
                // Before the look, so that nothing falls between the two.
                let Ok(next) = search.news() else { return };
                let started = Instant::now();
                let space = match search.session() {
                    Some(session) => match session.index.space(&folder, MOST_PARTS, &|| cancel.is_stopped()) {
                        Some(space) => space.map_err(|_| "not_in_index"),
                        // Dropping the job logs that it was cancelled.
                        None => return,
                    },
                    None => Err("index_is_off"),
                };
                match (&space, job.take()) {
                    (Ok(space), Some(job)) => job.done(Some(space.total.files)),
                    (Err(code), Some(job)) => job.failed(code),
                    (_, None) => {}
                }
                if last.as_ref() != Some(&space) {
                    last = Some(space.clone());
                    if !events.send(space) {
                        return;
                    }
                }
                let rest = (started.elapsed() * SHARE).max(REST);
                if wait_any(&[stop.handle(), next.handle()], None) == Some(0) || stop.wait(rest) {
                    return;
                }
            }
        })
    }

    /// Sends the empty folders below `folder` once. Folders of Windows, of programs and the user's own places are never
    /// among them. Each one was looked at on the drive a moment ago, so nothing in it can have been missed.
    pub fn empty_folders(&self, folder: PathBuf) -> io::Result<Running<Result<Empty, &'static str>>> {
        let search = self.clone();
        Running::start("empty folders", move |events, cancel| {
            let job = Job::start(events::SPACE_EMPTY);
            let stopped = || cancel.is_stopped();
            let Some(session) = search.session() else {
                job.failed("index_is_off");
                events.send(Err("index_is_off"));
                return;
            };
            let places = protected_places();
            let mut skip = [places.system.clone(), places.programs.clone()].concat();
            // Programs keep empty folders there on purpose.
            skip.extend(env::var_os("LOCALAPPDATA").and_then(|local| Some(Path::new(&local).parent()?.to_path_buf())));
            let found = if skip.iter().any(|skip| folder.starts_with(skip)) {
                Some(Ok(Vec::new()))
            } else {
                session.index.empty_folders(&folder, &skip, MOST_EMPTY + 1, &stopped)
            };
            let mut folders = match found {
                None => return,
                Some(Err(_)) => {
                    job.failed("not_in_index");
                    events.send(Err("not_in_index"));
                    return;
                }
                Some(Ok(folders)) => folders,
            };
            let has_more = folders.len() > MOST_EMPTY;
            folders.truncate(MOST_EMPTY);
            folders.retain(|folder| {
                let request =
                    DeleteRequest { items: std::slice::from_ref(folder), count: 1, has_bin: true, skip_bin: false };
                !stopped() && check_delete(request, &places).dangers.is_empty() && only_folders(folder)
            });
            if !stopped() {
                job.done(Some(folders.len() as u64));
                events.send(Ok(Empty { folders, has_more }));
            }
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/space.rs"]
mod tests;
