//! Searches a folder on the disk itself, for when the index is off or does not cover it.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use backend_core::{
    logs::{Job, events},
    search::{Filter, Words, rank, small_letter},
};

use crate::{
    drive::list::{CLOSED, FOLDER, ListError, item, list_folder},
    names::search::{Found, now},
};

/// Results are sent at least this often while there are any.
const SEND_EVERY: Duration = Duration::from_millis(50);

/// Searches `folder` and everything below it. Results arrive in batches, in no fixed order.
///
/// Returns how many names matched, or `None` when `stopped` said so.
/// Folders that cannot be read are skipped. Only `folder` itself is an error.
pub fn search_folder(
    folder: &Path,
    words: &Words,
    stopped: &dyn Fn() -> bool,
    found: &mut dyn FnMut(Vec<Found>),
) -> Result<Option<usize>, ListError> {
    let job = Job::start(events::SEARCH_RUN);
    let now = now();
    let (mut batch, mut total, mut sent) = (Vec::new(), 0, Instant::now());
    let mut waiting = vec![(folder.to_path_buf(), 1_u8)];
    while let Some((path, depth)) = waiting.pop() {
        if stopped() {
            return Ok(None);
        }
        let entries = match list_folder(&path) {
            Ok(entries) => entries,
            Err(error) if depth == 1 => {
                job.failed(error.code());
                return Err(error);
            }
            Err(_) => continue,
        };
        for entry in entries {
            let small: String = entry.name.to_string_lossy().chars().map(small_letter).collect();
            let is_folder = entry.flags & FOLDER != 0;
            let fits = |filter: &Filter| filter.fits(small.as_bytes(), is_folder, entry.size, entry.modified, now);
            let place = words.place(small.as_bytes()).filter(|_| words.filter().is_none_or(fits));
            if entry.flags & (FOLDER | CLOSED) == FOLDER {
                waiting.push((path.join(&entry.name), depth.saturating_add(1)));
            }
            if let Some(place) = place {
                total += 1;
                batch.push(Found {
                    path: path.join(&entry.name),
                    rank: rank(place, entry.modified, depth, now),
                    item: item(entry.name, entry.size, entry.modified, entry.flags),
                });
            }
        }
        if !batch.is_empty() && sent.elapsed() >= SEND_EVERY {
            found(std::mem::take(&mut batch));
            sent = Instant::now();
        }
    }
    if !batch.is_empty() {
        found(batch);
    }
    job.done(Some(total as u64));
    Ok(Some(total))
}
