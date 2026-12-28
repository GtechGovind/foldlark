//! What a running job says to the app, and whether it should go on.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use plugin_api::archives::{Part, Progress};

use crate::error::{CANCELLED, Code};

const EVERY: Duration = Duration::from_millis(100);

pub struct Talk<'a> {
    /// False when nobody wants the rest.
    send: &'a dyn Fn(Part) -> bool,
    now: Cell<Progress>,
    /// The sizes of the files are not known, so the bytes are those of the archive.
    counts_archive: Cell<bool>,
    sent: Cell<Instant>,
}

impl<'a> Talk<'a> {
    pub fn new(send: &'a dyn Fn(Part) -> bool) -> Self {
        Self { send, now: Cell::default(), counts_archive: Cell::new(true), sent: Cell::new(Instant::now()) }
    }

    /// Call it between small steps. Fails when the job was stopped.
    pub fn tick(&self) -> Result<(), Code> {
        if self.sent.get().elapsed() < EVERY {
            return Ok(());
        }
        self.sent.set(Instant::now());
        self.send(Part::Progress(self.now.get()))
    }

    pub fn send(&self, part: Part) -> Result<(), Code> {
        if (self.send)(part) { Ok(()) } else { Err(CANCELLED) }
    }

    pub fn left_out(&self, name: &str, code: Code) -> Result<(), Code> {
        self.send(Part::LeftOut { name: name.into(), code: code.into() })
    }

    /// From now on the bytes are those of the files.
    pub fn expect(&self, items: u64, bytes: u64) {
        self.counts_archive.set(false);
        self.now.set(Progress { items_done: 0, items_total: items, bytes_done: 0, bytes_total: bytes });
    }

    /// Begins to count from the start again.
    pub fn restart(&self) {
        self.counts_archive.set(true);
        self.now.set(Progress::default());
    }

    pub fn item_done(&self) {
        self.change(|now| now.items_done += 1);
    }

    pub fn moved(&self, bytes: u64) {
        if !self.counts_archive.get() {
            self.change(|now| now.bytes_done = (now.bytes_done + bytes).min(now.bytes_total));
        }
    }

    /// Bytes read from an archive of `size` bytes.
    pub fn consumed(&self, bytes: u64, size: u64) {
        if self.counts_archive.get() {
            // Some parts are read twice.
            self.change(|now| (now.bytes_done, now.bytes_total) = ((now.bytes_done + bytes).min(size), size));
        }
    }

    fn change(&self, change: impl FnOnce(&mut Progress)) {
        let mut now = self.now.get();
        change(&mut now);
        self.now.set(now);
    }
}
