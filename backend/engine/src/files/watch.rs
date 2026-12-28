//! Follows changes in an open folder.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use backend_core::logs::{Job, events};
use backend_system::folders::{FolderError, FolderWatch};

use super::{CHECK, FAR_LIMIT, Message, SHARE};
use crate::{Cancel, far::Far};

/// Follows `folder` on a thread of its own until `watching` is stopped. Returns once no change can be missed, false if
/// it cannot be followed, and an error when another PC does not answer. `cost` is how many milliseconds the last change
/// took to show.
pub(super) fn watch(
    folder: &Path,
    updates: Sender<Message>,
    cost: Arc<AtomicU64>,
    far: Option<&Far>,
    watching: &Cancel,
    cancel: &Cancel,
    meanwhile: &mut dyn FnMut(),
) -> Result<bool, &'static str> {
    let (ready, wait) = mpsc::channel();
    let Ok(stop) = watching.signal() else { return Ok(false) };
    let again = updates.clone();
    let alive = far.map(|far| far.watches(folder, watching, move || _ = again.send(Message::WatchEnded("network"))));
    let folder = folder.to_owned();
    let thread = thread::Builder::new().name("folder watch".into()).spawn(move || {
        let watch = FolderWatch::open(&folder);
        // Failed sends below mean the folder was closed.
        let _ = ready.send(watch.is_ok());
        let Ok(watch) = watch else { return };
        let rest = || Duration::from_millis(cost.load(Ordering::Relaxed)) * SHARE;
        let ended = watch.run(&stop, &rest, &mut |update| _ = updates.send(Message::Update(update)));
        drop(alive);
        if let Err(error) = ended {
            let _ = updates.send(Message::WatchEnded(error.code()));
        }
    });
    if thread.is_err() {
        return Ok(false);
    }
    if far.is_none() {
        return Ok(wait.recv().unwrap_or(false));
    }
    let started = Instant::now();
    while !cancel.is_stopped() {
        match wait.recv_timeout(CHECK) {
            Err(RecvTimeoutError::Timeout) if started.elapsed() < FAR_LIMIT => meanwhile(),
            Err(RecvTimeoutError::Timeout) => {
                let silent = FolderError::TimedOut.code();
                Job::start(events::FOLDER_OPEN).failed(silent);
                return Err(silent);
            }
            answer => return Ok(answer.unwrap_or(false)),
        }
    }
    Ok(false)
}
