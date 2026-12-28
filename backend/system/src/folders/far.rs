//! Lists folders on other PCs, which may stop answering at any moment.
//!
//! Windows can hold a thread for minutes then, so another thread does the reading and is left behind.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{RecvTimeoutError, channel},
    },
    thread,
    time::{Duration, Instant},
};

use backend_core::{items::Item, navigation::server_name};

use super::{
    FolderError,
    list::{is_link, read},
};
use crate::network::shares;

/// Without a word for this long, we give up.
const ANSWER_LIMIT: Duration = Duration::from_secs(20);
/// How often the caller hears that nothing came yet, so it can do other work.
const CHECK: Duration = Duration::from_millis(50);

enum Answer {
    Batch(Vec<Item>),
    End(Result<Option<u64>, FolderError>),
}

/// Like [`read`], but ends with `TimedOut` when the other PC does not answer. While we wait, `on_batch` gets empty
/// batches.
pub(super) fn read_far(
    folder: &Path,
    follows_links: bool,
    stopped: &dyn Fn() -> bool,
    on_batch: &mut dyn FnMut(Vec<Item>),
) -> Result<Option<u64>, FolderError> {
    let folder = folder.to_owned();
    let work = move |stopped: &dyn Fn() -> bool, on_batch: &mut dyn FnMut(Vec<Item>)| match server_name(&folder) {
        Some(server) => shares(server).map(|items| {
            let count = items.len() as u64;
            on_batch(items);
            Some(count)
        }),
        None if !follows_links && is_link(&folder) => Ok(Some(0)),
        None => read(&folder, &|_| {}, stopped, on_batch),
    };
    patiently(ANSWER_LIMIT, work, stopped, on_batch)
}

fn patiently(
    limit: Duration,
    work: impl FnOnce(&dyn Fn() -> bool, &mut dyn FnMut(Vec<Item>)) -> Result<Option<u64>, FolderError> + Send + 'static,
    stopped: &dyn Fn() -> bool,
    on_batch: &mut dyn FnMut(Vec<Item>),
) -> Result<Option<u64>, FolderError> {
    let (sender, answers) = channel();
    let given_up = Arc::new(AtomicBool::new(false));
    let is_over = given_up.clone();
    // Nobody joins the thread. It ends whenever Windows gives up.
    thread::Builder::new().name("far folder".into()).spawn(move || {
        let batches = sender.clone();
        // A closed channel means that nobody waits any more, which `is_over` says too.
        let result = work(&|| is_over.load(Ordering::Relaxed), &mut |items| _ = batches.send(Answer::Batch(items)));
        let _ = sender.send(Answer::End(result));
    })?;
    let mut heard = Instant::now();
    let result = loop {
        if stopped() {
            break Ok(None);
        }
        match answers.recv_timeout(CHECK) {
            Ok(Answer::Batch(items)) => {
                on_batch(items);
                heard = Instant::now();
            }
            Ok(Answer::End(result)) => return result,
            Err(RecvTimeoutError::Timeout) if heard.elapsed() < limit => on_batch(Vec::new()),
            Err(RecvTimeoutError::Timeout) => break Err(FolderError::TimedOut),
            Err(RecvTimeoutError::Disconnected) => break Err(FolderError::Other),
        }
    };
    given_up.store(true, Ordering::Relaxed);
    result
}

#[cfg(test)]
#[path = "../../tests/unit/folders/far.rs"]
mod tests;
