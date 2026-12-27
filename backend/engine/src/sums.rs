//! What a selection holds, added up in the background.

use std::{
    io,
    path::PathBuf,
    time::{Duration, Instant},
};

use backend_system::folders::sum_up;

pub use backend_system::folders::Sum;

use crate::{Running, files::Files};

/// Numbers that change faster cannot be read.
const SHOW_EVERY: Duration = Duration::from_millis(200);

/// What is known so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Added {
    pub sum: Sum,
    /// Nothing is left to add.
    pub is_done: bool,
}

impl Files {
    /// Adds up `items` with everything inside. Sends the numbers a few times a second, and once at the end.
    ///
    /// Drop the job when something else is selected.
    pub fn sum_up(&self, items: Vec<PathBuf>) -> io::Result<Running<Added>> {
        Running::start("add up", move |events, cancel| {
            let mut last = Instant::now();
            let mut show = |sum: &Sum| {
                if last.elapsed() >= SHOW_EVERY {
                    last = Instant::now();
                    events.send(Added { sum: *sum, is_done: false });
                }
            };
            if let Some(sum) = sum_up(&items, &|| cancel.is_stopped(), &mut show) {
                events.send(Added { sum, is_done: true });
            }
        })
    }
}
