//! What the caller can tell a running job: stand still, go on, or stop.

use std::sync::{
    Condvar, Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
};

/// Asked about ten times a second, on the caller's thread.
#[derive(Clone, Copy)]
pub struct Signals<'a> {
    /// When this turns true, the file being copied is removed again and the job ends.
    pub stopped: &'a dyn Fn() -> bool,
    /// While this is true nothing is read or written.
    pub paused: &'a dyn Fn() -> bool,
    /// Sleeps as long as `paused` is true and `stopped` is not.
    pub rest: &'a dyn Fn(),
}

impl Signals<'_> {
    /// For work that nobody pauses or stops.
    pub const NONE: Signals<'static> = Signals { stopped: &|| false, paused: &|| false, rest: &|| {} };
}

/// The same for the threads that do the work.
#[derive(Default)]
pub(super) struct Gate {
    stop: AtomicBool,
    rest: AtomicBool,
    threads: Mutex<Threads>,
    changed: Condvar,
}

#[derive(Default)]
struct Threads {
    working: usize,
    /// Those of them that wait in [`Gate::pass`].
    still: usize,
}

impl Gate {
    /// Passes on what the caller wants now.
    pub fn follow(&self, signals: Signals<'_>) {
        if (signals.stopped)() {
            self.stop();
        }
        self.change(&self.rest, (signals.paused)());
    }

    /// The same for work on the caller's own thread: it stands still right here.
    pub fn follow_here(&self, signals: Signals<'_>) {
        (signals.rest)();
        if (signals.stopped)() {
            self.stop();
        }
    }

    pub fn stop(&self) {
        self.change(&self.stop, true);
    }

    pub fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Does the part of one thread, so that [`Self::is_still`] knows of it.
    pub fn work(&self, work: impl FnOnce()) {
        self.lock().working += 1;
        work();
        self.lock().working -= 1;
    }

    /// Whether every thread waits in [`Self::pass`]. Then nothing happens before the next [`Self::follow`].
    pub fn is_still(&self) -> bool {
        let threads = self.lock();
        threads.still > 0 && threads.still == threads.working
    }

    /// Stands still as long as the job is paused. False when it must end.
    pub fn pass(&self) -> bool {
        if self.rest.load(Ordering::Relaxed) {
            let mut threads = self.lock();
            threads.still += 1;
            while self.rest.load(Ordering::Relaxed) && !self.is_stopped() {
                threads = self.changed.wait(threads).unwrap_or_else(PoisonError::into_inner);
            }
            threads.still -= 1;
        }
        !self.is_stopped()
    }

    fn change(&self, flag: &AtomicBool, on: bool) {
        // Under the lock, or a thread that is just about to wait would miss it.
        let _threads = self.lock();
        if flag.swap(on, Ordering::Relaxed) != on {
            self.changed.notify_all();
        }
    }

    fn lock(&self) -> MutexGuard<'_, Threads> {
        self.threads.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/signals.rs"]
mod tests;
