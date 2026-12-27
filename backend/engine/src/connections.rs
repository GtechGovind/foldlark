//! The list of all connections that the app and its plugins made. It stays on this PC.

use std::io;

use backend_core::logs::ledger::{Entry, Ledger};

use crate::{Running, Shared};

/// Cheap to clone.
#[derive(Clone)]
pub struct Connections(Ledger);

impl Connections {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self(Ledger::new(&shared.data, "app"))
    }

    /// The newest first, in one event. `Err` when the list cannot be read.
    pub fn read(&self) -> io::Result<Running<io::Result<Vec<Entry>>>> {
        let ledger = self.0.clone();
        Running::start("connections", move |events, _| _ = events.send(ledger.read()))
    }

    /// Removes the list from the disk. The one event says whether that worked.
    pub fn clear(&self) -> io::Result<Running<io::Result<()>>> {
        let ledger = self.0.clone();
        Running::start("clear connections", move |events, _| _ = events.send(ledger.clear()))
    }
}

#[cfg(test)]
#[path = "../tests/unit/connections.rs"]
mod tests;
