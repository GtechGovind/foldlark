//! Whether a job goes on, stands still or ends. The PC stays awake for it, but not while it stands still.

use std::{cell::RefCell, thread, time::Duration};

use backend_system::{operations::OperationError, shell::Awake};
use plugin_api::Wish;

use super::{talk::Talk, turns::Turn, work::Worker};

/// How often work that stands still looks whether it may go on.
const LOOK: Duration = Duration::from_millis(50);

/// One stretch of work.
pub struct Hold<'a> {
    talk: &'a Talk<'a>,
    turn: &'a Turn,
    /// Stopping the job does not count: these quick steps complete something that is half done.
    finish: bool,
    awake: RefCell<Option<Awake>>,
}

impl Worker<'_> {
    /// Call it right before the work.
    pub fn hold(&self, finish: bool) -> Hold<'_> {
        Hold { talk: self.talk, turn: &self.turn, finish, awake: RefCell::new(Some(Awake::new())) }
    }
}

impl Hold<'_> {
    pub fn stopped(&self) -> bool {
        // On a full disk the last steps still work.
        if self.finish { self.talk.halted() == Some(OperationError::DriveGone.code()) } else { self.talk.stopped() }
    }

    pub fn paused(&self) -> bool {
        let rests = !self.finish && self.turn.must_rest();
        if rests != self.awake.borrow().is_none() {
            self.awake.replace((!rests).then(Awake::new));
        }
        rests
    }

    /// The same for work in another program.
    pub fn wish(&self) -> Wish {
        if self.stopped() {
            Wish::Stop
        } else if self.paused() {
            Wish::Rest
        } else {
            Wish::GoOn
        }
    }

    /// Waits while the work has to stand still. False when it must end.
    pub fn may_go_on(&self) -> bool {
        loop {
            match self.wish() {
                Wish::GoOn => return true,
                Wish::Rest => thread::sleep(LOOK),
                Wish::Stop => return false,
            }
        }
    }
}
