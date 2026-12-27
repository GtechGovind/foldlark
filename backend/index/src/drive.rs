//! One drive or folder tree that is kept in the index.

use std::{
    path::PathBuf,
    sync::{
        Mutex, PoisonError, RwLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::Sender,
    },
};

use crate::{
    names::Names,
    watch::{Heard, Signal},
};

/// What the drive's thread is told.
pub enum Message {
    Heard(Heard),
    WatchEnded,
    Stop,
}

pub struct Drive {
    pub root: PathBuf,
    pub names: RwLock<Names>,
    /// False while the drive is not connected. Its names stay in memory but are not searched.
    pub online: AtomicBool,
    pub scanning: AtomicBool,
    /// Folders the last scan could not read.
    pub skipped: AtomicUsize,
    /// Ends the watcher.
    pub stop: Signal,
    pub stopping: AtomicBool,
    pub messages: Mutex<Sender<Message>>,
}

impl Drive {
    /// False when the drive's thread has ended.
    pub fn send(&self, message: Message) -> bool {
        self.messages.lock().unwrap_or_else(PoisonError::into_inner).send(message).is_ok()
    }

    pub fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::Acquire)
    }

    pub fn is_online(&self) -> bool {
        self.online.load(Ordering::Acquire)
    }

    /// Tells the drive's thread to save and end.
    pub fn end(&self) {
        self.stopping.store(true, Ordering::Release);
        self.stop.set();
        self.send(Message::Stop);
    }
}
