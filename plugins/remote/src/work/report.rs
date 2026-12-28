use std::{
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use backend_core::items::ItemKind;
use plugin_api::{Progress, remote::Part};

use super::Item;

/// Counts what several threads do and tells it, but not too often.
pub struct Report<'a> {
    send: &'a (dyn Fn(Part) + Sync),
    items_done: AtomicU64,
    items_total: AtomicU64,
    bytes_done: AtomicU64,
    bytes_total: AtomicU64,
    told: Mutex<Option<Instant>>,
}

impl<'a> Report<'a> {
    pub fn new(send: &'a (dyn Fn(Part) + Sync)) -> Self {
        Self {
            send,
            items_done: AtomicU64::new(0),
            items_total: AtomicU64::new(0),
            bytes_done: AtomicU64::new(0),
            bytes_total: AtomicU64::new(0),
            told: Mutex::new(None),
        }
    }

    pub fn expect(&self, items: &[Item], has_bytes: bool) {
        self.items_total.fetch_add(items.len() as u64, Relaxed);
        if has_bytes {
            let files = items.iter().filter(|item| item.entry.kind == ItemKind::File);
            self.bytes_total.fetch_add(files.map(|item| item.entry.size).sum(), Relaxed);
        }
        self.tell();
    }

    pub fn add(&self, items: u64, bytes: u64) {
        self.items_done.fetch_add(items, Relaxed);
        self.bytes_done.fetch_add(bytes, Relaxed);
        self.tell();
    }

    /// Bytes that must be sent again.
    pub fn take_back(&self, bytes: u64) {
        self.bytes_done.fetch_sub(bytes, Relaxed);
    }

    fn tell(&self) {
        let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        if told.is_none_or(|told| told.elapsed() >= Duration::from_millis(100)) {
            *told = Some(Instant::now());
            self.flush();
        }
    }

    pub fn flush(&self) {
        (self.send)(Part::Progress(Progress {
            items_done: self.items_done.load(Relaxed),
            items_total: self.items_total.load(Relaxed),
            bytes_done: self.bytes_done.load(Relaxed),
            bytes_total: self.bytes_total.load(Relaxed),
        }));
    }
}
