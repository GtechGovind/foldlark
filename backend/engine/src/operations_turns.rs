//! Lets operations run one after another, in the order the user started them.

use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

/// How often a waiting job checks whether it was cancelled.
const CHECK: Duration = Duration::from_millis(50);

#[derive(Clone, Default)]
pub struct Turns(Arc<Line>);

#[derive(Default)]
struct Line {
    waiting: Mutex<Waiting>,
    moved: Condvar,
}

#[derive(Default)]
struct Waiting {
    tickets: VecDeque<u64>,
    next: u64,
}

/// A place in the line. Dropping it lets the next one go.
pub struct Turn {
    line: Arc<Line>,
    ticket: u64,
}

impl Turns {
    /// Takes the last place in the line. Quick, so the window may call it.
    pub fn join(&self) -> Turn {
        let mut waiting = self.0.lock();
        let ticket = waiting.next;
        waiting.next += 1;
        waiting.tickets.push_back(ticket);
        Turn { line: self.0.clone(), ticket }
    }
}

impl Turn {
    pub fn is_now(&self) -> bool {
        self.line.lock().tickets.front() == Some(&self.ticket)
    }

    /// Waits for the turn. False when `stopped` came first.
    pub fn wait(&self, stopped: &dyn Fn() -> bool) -> bool {
        let mut waiting = self.line.lock();
        while waiting.tickets.front() != Some(&self.ticket) {
            if stopped() {
                return false;
            }
            waiting = self.line.moved.wait_timeout(waiting, CHECK).unwrap_or_else(PoisonError::into_inner).0;
        }
        true
    }

    /// Lets the next one go. Join the returned line again to go on.
    pub fn leave(&self) -> Turns {
        self.line.lock().tickets.retain(|ticket| *ticket != self.ticket);
        self.line.moved.notify_all();
        Turns(self.line.clone())
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.leave();
    }
}

impl Line {
    fn lock(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
