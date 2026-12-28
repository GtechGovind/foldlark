//! Wakes those who wait for something new in the index, so that nobody has to look again and again.

use std::{
    io,
    sync::{Arc, Mutex, Weak},
};

use backend_system::signal::Signal;

use crate::lock;

/// Where one says that something changed, and others wait for it.
#[derive(Default)]
pub struct News(Mutex<Vec<Weak<Signal>>>);

impl News {
    /// Is set at the next change after this call.
    pub fn next(&self) -> io::Result<Arc<Signal>> {
        let signal = Arc::new(Signal::new()?);
        lock(&self.0).push(Arc::downgrade(&signal));
        Ok(signal)
    }

    pub(crate) fn tell(&self) {
        for signal in lock(&self.0).drain(..).filter_map(|signal| signal.upgrade()) {
            signal.set();
        }
    }
}
