//! What a running operation says to the window, and hears from it.

use std::{
    cell::{Cell, RefCell},
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

use backend_system::operations::{self as system, OperationError};

use super::{Event, Failure, Progress, Reply};
use crate::{Cancel, Events};

/// How often a waiting question checks whether the job was cancelled.
const CHECK: Duration = Duration::from_millis(50);
/// The speed shown is an average over about this many seconds.
const SMOOTH: f64 = 3.0;

pub struct Talk<'a> {
    events: &'a Events<Event>,
    cancel: &'a Cancel,
    stop: Cancel,
    replies: Receiver<Reply>,
    /// Set when going on makes no sense, such as on a full disk.
    halted: Cell<Option<&'static str>>,
    speed: RefCell<Speed>,
}

struct Speed {
    /// What earlier batches did. Windows starts at zero for each one.
    before: system::Progress,
    last: Instant,
    last_bytes: u64,
    average: f64,
}

impl<'a> Talk<'a> {
    pub fn new(events: &'a Events<Event>, cancel: &'a Cancel, stop: Cancel, replies: Receiver<Reply>) -> Self {
        let speed = Speed { before: Default::default(), last: Instant::now(), last_bytes: 0, average: 0.0 };
        Self { events, cancel, stop, replies, halted: Cell::new(None), speed: speed.into() }
    }

    pub fn tell(&self, event: Event) {
        // Nobody listens after the job was dropped, and then it is cancelled too.
        self.events.send(event);
    }

    /// The user stopped the job, or the window is gone.
    pub fn cancelled(&self) -> bool {
        self.cancel.is_stopped() || self.stop.is_stopped()
    }

    pub fn stopped(&self) -> bool {
        self.cancelled() || self.halted.get().is_some()
    }

    pub fn halted(&self) -> Option<&'static str> {
        self.halted.get()
    }

    /// Stops the whole job when `reason` would hit every other file too.
    pub fn halt_on(&self, reason: OperationError) {
        if matches!(reason, OperationError::DiskFull | OperationError::DriveGone | OperationError::ReadOnlyDrive) {
            self.halted.set(self.halted.get().or(Some(reason.code())));
        }
    }

    pub fn failed(&self, failures: Vec<Failure>) {
        if !failures.is_empty() {
            self.tell(Event::Failed(failures));
        }
    }

    /// An answer that is already here.
    pub fn reply_now(&self) -> Option<Reply> {
        self.replies.try_recv().ok()
    }

    /// Waits for an answer. `None` when the job was stopped.
    pub fn wait_reply(&self) -> Option<Reply> {
        while !self.stopped() {
            match self.replies.recv_timeout(CHECK) {
                Ok(reply) => return Some(reply),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
        None
    }

    /// Passes on how far Windows is, with speed and time left.
    pub fn progress(&self, now: &system::Progress) {
        let mut speed = self.speed.borrow_mut();
        let bytes_done = speed.before.bytes_done + now.bytes_done;
        let bytes_total = speed.before.bytes_total + now.bytes_total;
        let seconds = speed.last.elapsed().as_secs_f64();
        if seconds > 0.0 {
            let current = bytes_done.saturating_sub(speed.last_bytes) as f64 / seconds;
            // The first second has no history to average with.
            let weight = if speed.average == 0.0 { 1.0 } else { (seconds / SMOOTH).min(1.0) };
            speed.average += (current - speed.average) * weight;
            speed.last = Instant::now();
            speed.last_bytes = bytes_done;
        }
        let rest = bytes_total.saturating_sub(bytes_done) as f64;
        let left = (speed.average >= 1.0).then(|| Duration::try_from_secs_f64(rest / speed.average).ok()).flatten();
        self.tell(Event::Progress(Progress {
            items_done: speed.before.items_done + now.items_done,
            items_total: speed.before.items_total + now.items_total,
            bytes_done,
            bytes_total,
            speed: speed.average as u64,
            left,
        }));
    }

    /// Counts a finished batch, so the next one goes on from there.
    pub fn batch_ended(&self, last: &system::Progress) {
        let mut speed = self.speed.borrow_mut();
        speed.before.items_done += last.items_done;
        speed.before.items_total += last.items_total;
        speed.before.bytes_done += last.bytes_done;
        speed.before.bytes_total += last.bytes_total;
    }
}
