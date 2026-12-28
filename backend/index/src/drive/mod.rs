//! One drive or folder tree that is kept in the index.

mod changes;
pub(crate) mod follow;
pub(crate) mod journal;
pub(crate) mod list;
pub(crate) mod refresh;
pub(crate) mod watch;

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError, RwLock,
        atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering},
        mpsc::Sender,
    },
};

use backend_system::signal::Signal;

use crate::{drive::watch::Heard, names::Names, names::search::now, news::News};

/// Changes that may wait while the drive is read. With more, reading it once again is less work.
pub const MOST_WAITING: usize = 100_000;

/// Seconds after a search in which changes are followed at once.
const WANTED: u32 = 60;

/// What the drive's thread is told.
pub enum Message {
    Heard(Heard),
    /// Someone searches, so what was collected counts now.
    Wanted,
    WatchEnded,
    Stop,
}

pub struct Drive {
    pub root: PathBuf,
    pub names: RwLock<Names>,
    /// False while the drive is not connected.
    pub online: AtomicBool,
    /// True from the start, because until the first scan has ended names may be missing.
    pub scanning: AtomicBool,
    /// Folders the last scan could not read.
    pub skipped: AtomicUsize,
    /// Bytes of the saved copy on the disk.
    pub saved: AtomicU64,
    /// When the names were last known to be right, in seconds since 1970. Zero for never.
    pub updated: AtomicU32,
    /// Changes that were heard and are not in `names` yet.
    pub waiting: AtomicUsize,
    /// Some changes were lost, and the look at everything that finds them is still to come.
    lost: AtomicBool,
    /// When someone searched last, in seconds since 1970.
    wanted: AtomicU32,
    /// Ends the watcher.
    pub stop: Signal,
    pub stopping: AtomicBool,
    pub messages: Mutex<Sender<Message>>,
    /// The last [`Self::size`], for when the names are being changed.
    size: Mutex<(usize, usize)>,
    /// Told whenever the names are others.
    pub news: Arc<News>,
}

impl Drive {
    pub fn new(root: PathBuf, names: Names, stop: Signal, messages: Sender<Message>) -> Self {
        Self {
            root,
            names: RwLock::new(names),
            online: AtomicBool::new(false),
            scanning: AtomicBool::new(true),
            skipped: AtomicUsize::new(0),
            saved: AtomicU64::new(0),
            updated: AtomicU32::new(0),
            waiting: AtomicUsize::new(0),
            lost: AtomicBool::new(false),
            wanted: AtomicU32::new(0),
            stop,
            stopping: AtomicBool::new(false),
            messages: Mutex::new(messages),
            size: Mutex::default(),
            news: Arc::default(),
        }
    }

    /// False when the drive's thread has ended.
    pub fn send(&self, message: Message) -> bool {
        self.messages.lock().unwrap_or_else(PoisonError::into_inner).send(message).is_ok()
    }

    /// Passes on what the watcher heard, but never more than fits in a sensible amount of memory.
    pub fn hear(&self, heard: Heard) -> bool {
        let count = if let Heard::Changes(changes) = &heard { changes.len() } else { 0 };
        let is_too_much = count > 0 && self.waiting.load(Ordering::Relaxed) > MOST_WAITING;
        if is_too_much || matches!(heard, Heard::Overflow) {
            self.lost.store(true, Ordering::Release);
            self.news.fell_behind();
            return self.send(Message::Heard(Heard::Overflow));
        }
        if count > 0 && self.waiting.fetch_add(count, Ordering::Relaxed) == 0 {
            self.news.fell_behind();
        }
        self.send(Message::Heard(heard))
    }

    /// Someone searches. The first time after a while, the thread is woken to catch up.
    pub fn want(&self) {
        let was_wanted = self.is_wanted();
        self.wanted.store(now(), Ordering::Relaxed);
        if !was_wanted {
            self.send(Message::Wanted);
        }
    }

    pub fn is_wanted(&self) -> bool {
        now().saturating_sub(self.wanted.load(Ordering::Relaxed)) < WANTED
    }

    /// Something changed that a search does not see yet.
    pub fn is_behind(&self) -> bool {
        self.waiting.load(Ordering::Relaxed) > 0 || self.lost.load(Ordering::Acquire)
    }

    /// Everything is looked at from now on. What gets lost during that needs another look.
    pub fn look_begins(&self) {
        self.scanning.store(true, Ordering::Release);
        self.lost.store(false, Ordering::Release);
    }

    /// `count` changes are in the names now.
    pub fn applied(&self, count: usize) {
        self.waiting.fetch_sub(count, Ordering::Relaxed);
    }

    /// How many entries there are, and the bytes they take in memory. Never waits.
    pub fn size(&self) -> (usize, usize) {
        let mut last = self.size.lock().unwrap_or_else(PoisonError::into_inner);
        if let Ok(names) = self.names.try_read() {
            *last = (names.count(), names.memory());
        }
        *last
    }

    pub fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::Acquire)
    }

    pub fn is_online(&self) -> bool {
        self.online.load(Ordering::Acquire)
    }

    /// Whether every name was known at some time. Before that, sums would be far too small.
    pub fn is_known(&self) -> bool {
        self.is_online() && self.updated.load(Ordering::Relaxed) != 0
    }

    pub fn is_right_now(&self) {
        self.updated.store(now(), Ordering::Relaxed);
    }

    /// Tells the drive's thread to save and end.
    pub fn end(&self) {
        self.stopping.store(true, Ordering::Release);
        self.stop.set();
        self.send(Message::Stop);
    }
}
