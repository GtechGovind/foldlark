// Added by Undofold. Not part of the original library.

use std::{
    sync::{Condvar, Mutex, PoisonError},
    time::{Duration, Instant},
};

/// Frames go on this long after the last one that was needed, so that a pause in a movement does not
/// stop them.
const LINGER: Duration = Duration::from_millis(250);
/// How often a resting thread looks at what Windows does not announce: a lost graphics device, and a
/// window that another desktop hides or shows.
const LOOK: Duration = Duration::from_secs(1);

/// Whether any window needs frames now. The original library invalidates every window at each refresh
/// of the screen, which costs processor time also when nothing happens. With this, the thread that
/// follows the screen rests until a window asks.
pub(crate) struct FrameBeat {
    until: Mutex<Instant>,
    asked: Condvar,
}

impl FrameBeat {
    pub(crate) fn new() -> Self {
        Self { until: Mutex::new(Instant::now() + LINGER), asked: Condvar::new() }
    }

    pub(crate) fn wake(&self) {
        let now = Instant::now();
        let mut until = self.until.lock().unwrap_or_else(PoisonError::into_inner);
        let rests = *until <= now;
        *until = now + LINGER;
        if rests {
            self.asked.notify_all();
        }
    }

    /// Returns at once with true while frames are needed. Rests otherwise, until a window asks (true) or
    /// it is time for a look (false).
    pub(crate) fn wait(&self) -> bool {
        let until = self.until.lock().unwrap_or_else(PoisonError::into_inner);
        let rests = |until: &mut Instant| *until <= Instant::now();
        let (_until, waited) =
            self.asked.wait_timeout_while(until, LOOK, rests).unwrap_or_else(PoisonError::into_inner);
        !waited.timed_out()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, thread};

    #[test]
    fn frames_end_after_a_while_and_begin_again_at_once() {
        let beat = Arc::new(FrameBeat::new());
        assert!(beat.wait());
        thread::sleep(LINGER);
        let began = Instant::now();
        assert!(!beat.wait());
        assert!(began.elapsed() >= LOOK);

        let resting = beat.clone();
        let thread = thread::spawn(move || resting.wait());
        thread::sleep(Duration::from_millis(100));
        beat.wake();
        assert!(thread.join().unwrap());
        assert!(beat.wait());
    }
}
