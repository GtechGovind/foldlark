//! Asks many add-ons at once and waits for each only so long.

use std::{
    collections::HashSet,
    sync::{
        Mutex, MutexGuard, PoisonError,
        mpsc::{RecvTimeoutError, channel},
    },
    time::{Duration, Instant},
};

use crate::threads;

/// An add-on that takes longer is left out.
pub const LIMIT: Duration = Duration::from_secs(2);
/// Quick answers wait this long for each other, so that they come in the same order every time.
const TOGETHER: Duration = Duration::from_millis(if cfg!(test) { 300 } else { 120 });
/// How often it looks whether the answers are still wanted.
const LOOK: Duration = Duration::from_millis(50);

/// Add-ons that still have not answered an older question. Asking again would only make one more hang.
static HANGING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// One add-on to ask.
pub struct Job<T> {
    pub id: String,
    pub ask: Box<dyn FnOnce() -> T + Send>,
}

/// Asks all at the same time and gives each answer with the place of its job. `None` means too slow.
///
/// Stops early when `is_wanted` says so.
pub fn ask_all<T: Send + 'static>(
    jobs: Vec<Job<T>>,
    limit: Duration,
    is_wanted: &dyn Fn() -> bool,
    on_answer: &mut dyn FnMut(usize, Option<T>),
) {
    let started = Instant::now();
    let (sender, answers) = channel();
    let mut waiting = Vec::new();
    for (at, job) in jobs.into_iter().enumerate() {
        waiting.push(at);
        if !hanging().get_or_insert_default().insert(job.id.clone()) {
            continue;
        }
        let (sender, id) = (sender.clone(), job.id.clone());
        let begun = threads::start("add-on", move || {
            let answer = (job.ask)();
            forget(&id);
            // Nobody listens any more when it took too long.
            let _ = sender.send((at, answer));
        });
        if begun.is_err() {
            forget(&job.id);
        }
    }
    drop(sender);

    let mut first = Some(Vec::new());
    while is_wanted() {
        let until = if first.is_some() { TOGETHER.min(limit) } else { limit };
        let left = until.saturating_sub(started.elapsed());
        match (answers.recv_timeout(left.min(LOOK)), &mut first) {
            (Ok((at, answer)), first) => {
                waiting.retain(|other| *other != at);
                match first {
                    Some(first) => first.push((at, answer)),
                    None => on_answer(at, Some(answer)),
                }
            }
            (Err(RecvTimeoutError::Timeout), _) if !left.is_zero() => {}
            (Err(_), Some(together)) => {
                together.sort_by_key(|(at, _)| *at);
                for (at, answer) in first.take().into_iter().flatten() {
                    on_answer(at, Some(answer));
                }
            }
            (Err(_), None) => return waiting.into_iter().for_each(|at| on_answer(at, None)),
        }
    }
}

fn forget(id: &str) {
    if let Some(hanging) = &mut *hanging() {
        hanging.remove(id);
    }
}

fn hanging() -> MutexGuard<'static, Option<HashSet<String>>> {
    HANGING.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
#[path = "../tests/unit/jobs.rs"]
mod tests;
