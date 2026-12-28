//! Ends work that waits for a server, at once and from another thread, or lets it stand still.

use std::{
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use crate::session::{CANCELLED, Problem};

/// Belongs to one question.
#[derive(Default)]
pub struct Stop {
    is_set: AtomicBool,
    rests: AtomicBool,
    aborters: Mutex<Aborters>,
}

#[derive(Default)]
struct Aborters {
    next: u64,
    open: Vec<(u64, Box<dyn Fn() + Send>)>,
}

/// Takes the action away again.
pub struct During<'a>(&'a Stop, u64);

impl Stop {
    pub fn set(&self) {
        // Before the lock, so `during` either sees this or leaves its action for us.
        self.is_set.store(true, Ordering::SeqCst);
        self.lock().open.iter().for_each(|(_, abort)| abort());
    }

    pub fn is_set(&self) -> bool {
        self.is_set.load(Ordering::SeqCst)
    }

    /// Lets all work stand still at its next [`Self::check`], or go on.
    pub fn rest(&self, rests: bool) {
        self.rests.store(rests, Ordering::SeqCst);
    }

    /// Call it between small steps. It waits while the work has to stand still.
    pub fn check(&self) -> Result<(), Problem> {
        while self.rests.load(Ordering::SeqCst) && !self.is_set() {
            thread::sleep(Duration::from_millis(20));
        }
        if self.is_set() { Err(CANCELLED) } else { Ok(()) }
    }

    /// Calls `abort` when the user stops, as long as the result lives.
    pub fn during(&self, abort: Box<dyn Fn() + Send>) -> During<'_> {
        let mut aborters = self.lock();
        if self.is_set() {
            abort();
        }
        aborters.next += 1;
        let number = aborters.next;
        aborters.open.push((number, abort));
        During(self, number)
    }

    /// Waits, but not longer than the user wants.
    pub fn sleep(&self, time: Duration) -> Result<(), Problem> {
        let started = Instant::now();
        while started.elapsed() < time {
            self.check()?;
            thread::sleep(Duration::from_millis(20));
        }
        self.check()
    }

    fn lock(&self) -> MutexGuard<'_, Aborters> {
        self.aborters.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for During<'_> {
    fn drop(&mut self) {
        self.0.lock().open.retain(|(number, _)| *number != self.1);
    }
}
