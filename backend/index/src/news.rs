//! Wakes those who wait for something new in the index, so that nobody has to look again and again.

use std::{
    io,
    sync::{Arc, Mutex, Weak},
};

use backend_system::signal::Signal;

use crate::lock;

/// Where one says that something changed, and others wait for it.
#[derive(Default)]
pub struct News {
    changed: Waiting,
    /// Those who also want to know at once that the index fell behind.
    early: Waiting,
}

type Waiting = Mutex<Vec<Weak<Signal>>>;

impl News {
    /// Is set at the next change after this call.
    pub fn next(&self) -> io::Result<Arc<Signal>> {
        wait_in(&self.changed)
    }

    /// Like [`Self::next`], and is also set when [`crate::Index::is_behind`] turns true.
    pub fn next_early(&self) -> io::Result<Arc<Signal>> {
        wait_in(&self.early)
    }

    pub(crate) fn tell(&self) {
        wake(&self.changed);
        wake(&self.early);
    }

    pub(crate) fn fell_behind(&self) {
        wake(&self.early);
    }
}

fn wait_in(waiting: &Waiting) -> io::Result<Arc<Signal>> {
    let signal = Arc::new(Signal::new()?);
    lock(waiting).push(Arc::downgrade(&signal));
    Ok(signal)
}

fn wake(waiting: &Waiting) {
    for signal in lock(waiting).drain(..).filter_map(|signal| signal.upgrade()) {
        signal.set();
    }
}
