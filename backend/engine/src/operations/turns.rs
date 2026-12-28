//! The queue: who works now, who waits, and in what order.
//!
//! `core::operations::queue` says which jobs disturb each other. All others run side by side.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use backend_core::operations::queue::Claims;

#[derive(Clone, Default)]
pub struct Turns(Arc<Line>);

#[derive(Default)]
struct Line {
    tickets: Mutex<Tickets>,
    moved: Condvar,
}

#[derive(Default)]
struct Tickets {
    /// In the order they should run.
    list: Vec<Ticket>,
    next: u64,
}

struct Ticket {
    id: u64,
    /// Not known yet when `None`. Until then the ones behind it wait, so that the order stays the user's.
    claims: Option<Claims>,
    state: State,
    /// The user wants it to stand still.
    paused: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Waiting,
    Running,
    /// Stopped halfway by the user. It keeps its files, but its drive is free for others.
    Paused,
    /// Waits for an answer. Everything is free meanwhile.
    Away,
}

/// A place in the line. Dropping it lets the next ones go.
pub struct Turn {
    line: Arc<Line>,
    id: u64,
}

/// The window's hold on a place in the line.
#[derive(Clone)]
pub struct InLine {
    line: Arc<Line>,
    id: u64,
}

impl Turns {
    /// Takes the last place in the line. Quick, so the window may call it.
    pub fn join(&self) -> Turn {
        let mut tickets = self.0.lock();
        let id = tickets.next;
        tickets.next += 1;
        tickets.list.push(Ticket { id, claims: None, state: State::Waiting, paused: false });
        Turn { line: self.0.clone(), id }
    }
}

impl Turn {
    pub fn place(&self) -> InLine {
        InLine { line: self.line.clone(), id: self.id }
    }

    /// Says what the job will touch. Until then all later ones wait for it.
    pub fn claim(&self, claims: Claims) {
        self.line.change(self.id, |ticket| ticket.claims = Some(claims));
    }

    /// Whoever stops the job calls this afterwards, to wake it from [`Self::wait`] and [`Self::rest`].
    pub fn waker(&self) -> impl Fn() + Send + use<> {
        let line = self.line.clone();
        move || line.wake()
    }

    /// Waits for the turn, and calls `waits` once when it does not come at once. False when `stopped` came first.
    pub fn wait(&self, stopped: &dyn Fn() -> bool, waits: &dyn Fn()) -> bool {
        let mut told = false;
        let mut tickets = self.line.lock();
        loop {
            if stopped() {
                return false;
            }
            if let Some(at) = tickets.place(self.id).filter(|at| tickets.may_start(*at)) {
                tickets.list[at].state = State::Running;
                return true;
            }
            if !std::mem::replace(&mut told, true) {
                // Without the lock: whoever is told may be stopping this very job.
                drop(tickets);
                waits();
                tickets = self.line.lock();
                continue;
            }
            tickets = self.line.sleep(tickets);
        }
    }

    /// Lets the others go while this job waits for an answer.
    pub fn leave(&self) {
        self.line.change(self.id, |ticket| ticket.state = State::Away);
    }

    /// Goes to the end of the line after an answer. Call [`Self::wait`] next.
    pub fn come_back(&self) {
        let mut tickets = self.line.lock();
        if let Some(at) = tickets.place(self.id) {
            let mut ticket = tickets.list.remove(at);
            ticket.state = State::Waiting;
            tickets.list.push(ticket);
        }
    }

    /// Whether a running job must stand still now: the user paused it, or its drive was given away meanwhile.
    pub fn must_rest(&self) -> bool {
        self.rests(&mut self.line.lock())
    }

    /// Sleeps as long as a running job must stand still, or until `stopped`.
    pub fn rest(&self, stopped: &dyn Fn() -> bool) {
        let mut tickets = self.line.lock();
        while !stopped() && self.rests(&mut tickets) {
            tickets = self.line.sleep(tickets);
        }
    }

    fn rests(&self, tickets: &mut Tickets) -> bool {
        let Some(at) = tickets.place(self.id) else { return false };
        if tickets.list[at].state == State::Away {
            // It is not in the way of anybody, and nobody of it.
            return tickets.list[at].paused;
        }
        let rests = tickets.list[at].paused || !tickets.may_go_on(at);
        let state = if rests { State::Paused } else { State::Running };
        if std::mem::replace(&mut tickets.list[at].state, state) != state {
            self.line.moved.notify_all();
        }
        rests
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.line.lock().list.retain(|ticket| ticket.id != self.id);
        self.line.moved.notify_all();
    }
}

impl InLine {
    pub fn pause(&self, paused: bool) {
        self.line.change(self.id, |ticket| ticket.paused = paused);
    }

    /// Runs before the others that wait, but never before one that touches the same files.
    pub fn go_first(&self) {
        let mut tickets = self.line.lock();
        let Some(mut at) = tickets.place(self.id) else { return };
        while at > 0 && !tickets.list[at - 1].shares_files(&tickets.list[at]) {
            tickets.list.swap(at - 1, at);
            at -= 1;
        }
        self.line.moved.notify_all();
    }
}

impl Ticket {
    fn shares_files(&self, other: &Self) -> bool {
        match (&self.claims, &other.claims) {
            (Some(one), Some(other)) => one.share_files(other),
            _ => true,
        }
    }

    fn shares_drive(&self, other: &Self) -> bool {
        matches!((&self.claims, &other.claims), (Some(one), Some(other)) if one.share_drive(other))
    }

    fn is_at_work(&self) -> bool {
        matches!(self.state, State::Running | State::Paused)
    }
}

impl Tickets {
    fn place(&self, id: u64) -> Option<usize> {
        self.list.iter().position(|ticket| ticket.id == id)
    }

    fn may_start(&self, at: usize) -> bool {
        let this = &self.list[at];
        !this.paused
            && this.claims.is_some()
            && self.list.iter().enumerate().all(|(other_at, other)| {
                let is_before = other.is_at_work() || other.state == State::Waiting && other_at < at;
                // One that the user paused does not need its drive now.
                other_at == at || !is_before || !this.shares_files(other) && (other.paused || !this.shares_drive(other))
            })
    }

    /// Its files are its own already. Only its drive may be busy.
    fn may_go_on(&self, at: usize) -> bool {
        let this = &self.list[at];
        this.state == State::Running
            || !self.list.iter().any(|other| {
                other.id != this.id && other.state == State::Running && !other.paused && this.shares_drive(other)
            })
    }
}

impl Line {
    fn lock(&self) -> MutexGuard<'_, Tickets> {
        self.tickets.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sleep<'a>(&self, tickets: MutexGuard<'a, Tickets>) -> MutexGuard<'a, Tickets> {
        self.moved.wait(tickets).unwrap_or_else(PoisonError::into_inner)
    }

    fn wake(&self) {
        // Under the lock, or one that has just looked and is about to sleep would miss it.
        let _tickets = self.lock();
        self.moved.notify_all();
    }

    fn change(&self, id: u64, change: impl FnOnce(&mut Ticket)) {
        let mut tickets = self.lock();
        if let Some(at) = tickets.place(id) {
            change(&mut tickets.list[at]);
        }
        self.moved.notify_all();
    }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/turns.rs"]
mod tests;
