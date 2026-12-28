//! What the caller can tell a running job: stand still, go on, or stop.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

/// How often a job that stands still looks whether it may go on.
const LOOK: Duration = Duration::from_millis(20);

/// Asked about ten times a second, on the caller's thread.
#[derive(Clone, Copy)]
pub struct Signals<'a> {
    /// When this turns true, the file being copied is removed again and the job ends.
    pub stopped: &'a dyn Fn() -> bool,
    /// While this is true nothing is read or written.
    pub paused: &'a dyn Fn() -> bool,
}

/// The same for the threads that do the work.
#[derive(Default)]
pub(super) struct Gate {
    stop: AtomicBool,
    rest: AtomicBool,
}

impl Gate {
    /// Passes on what the caller wants now.
    pub fn follow(&self, signals: Signals<'_>) {
        if (signals.stopped)() {
            self.stop();
        }
        self.rest.store((signals.paused)(), Ordering::Relaxed);
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Stands still as long as the job is paused. False when it must end.
    pub fn pass(&self) -> bool {
        while self.rest.load(Ordering::Relaxed) && !self.is_stopped() {
            thread::sleep(LOOK);
        }
        !self.is_stopped()
    }
}
