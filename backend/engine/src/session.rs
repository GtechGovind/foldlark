//! The index from turning it on to turning it off: which drives it holds, and when it begins.

use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use backend_core::{
    locks::lock,
    logs::{Job, events},
};
use backend_index::{DriveStatus, Index, News};
use backend_system::{
    drives::{DriveKind, DriveState, list_drives, watch_drives},
    signal::{Signal, wait_any},
};

use crate::index::join;

/// The window has just been drawn, so its first folder and pictures go first. A search ends the wait.
const QUIET: Duration = Duration::from_secs(3);

/// Tells each drive that can be indexed, until the first function says stop. Tests have their own.
pub type FindDrives = Arc<dyn Fn(&dyn Fn() -> bool, &mut dyn FnMut(PathBuf)) + Send + Sync>;

/// The index from turning it on to turning it off.
pub struct Session {
    pub index: Index,
    find: FindDrives,
    pub stop: Arc<Signal>,
    /// Someone searches, so the names are needed now.
    hurry: Signal,
    /// The drives were looked at once.
    has_looked: AtomicBool,
    pub choice: Mutex<Choice>,
    /// Held while a drive is added or let go, which may take a while. `choice` never is.
    applying: Mutex<()>,
    /// Threads that ask the drives. A sleeping one takes long to answer.
    asking: Mutex<Vec<JoinHandle<()>>>,
}

#[derive(Default)]
pub struct Choice {
    /// Drives to leave out, as the settings name them.
    pub skips: Vec<String>,
    /// Those of them that are here now.
    pub left_out: Vec<PathBuf>,
}

impl Session {
    pub fn new(folder: &Path, skips: Vec<String>, find: FindDrives, news: Arc<News>) -> io::Result<Self> {
        Ok(Self {
            index: Index::telling(folder, news),
            find,
            stop: Arc::new(Signal::new()?),
            hurry: Signal::new()?,
            has_looked: AtomicBool::new(false),
            choice: Mutex::new(Choice { skips, left_out: Vec::new() }),
            applying: Mutex::default(),
            asking: Mutex::default(),
        })
    }

    /// Lets the index begin now, because someone searches.
    pub fn hurry(&self) {
        if !self.has_looked.load(Ordering::Relaxed) {
            self.hurry.set();
        }
    }

    /// Whether names may still be missing.
    pub fn is_reading(&self) -> bool {
        let drives = self.index.status();
        self.is_starting(&drives) || drives.iter().any(is_reading)
    }

    /// The drives are not known yet.
    pub fn is_starting(&self, drives: &[DriveStatus]) -> bool {
        drives.is_empty() && !self.has_looked.load(Ordering::Relaxed)
    }

    /// Adds each drive when it comes, until `stop`. The index notices by itself when one goes.
    pub fn run(self: &Arc<Self>, at_once: bool) {
        let limit = if at_once { Duration::ZERO } else { QUIET };
        if wait_any(&[self.stop.handle(), self.hurry.handle()], Some(limit)) != Some(0) {
            watch_drives(&self.stop, &mut || self.ask_drives());
        }
        for thread in std::mem::take(&mut *lock(&self.asking)) {
            join(Some(thread));
        }
        // A search may still hold the session, so the threads are not left to the last owner.
        self.index.close();
    }

    /// Asks all drives, on a thread of its own because one that sleeps takes long to answer.
    pub fn ask_drives(self: &Arc<Self>) {
        let session = self.clone();
        let ask = move || {
            (session.find)(&|| session.stop.is_set(), &mut |root| session.take_or_leave(&root));
            session.has_looked.store(true, Ordering::Relaxed);
        };
        let mut asking = lock(&self.asking);
        asking.retain(|thread| !thread.is_finished());
        // `run` has already collected these threads when it is stopping.
        if self.stop.is_set() {
            return;
        }
        match thread::Builder::new().name("index-drives".into()).spawn(ask) {
            Ok(thread) => asking.push(thread),
            Err(_) => Job::start(events::INDEX_SCAN).failed("no_thread"),
        }
    }

    fn take_or_leave(&self, root: &Path) {
        // One at a time and always by the newest choice, so an older answer cannot undo it.
        let _one = lock(&self.applying);
        let skip = {
            let mut choice = lock(&self.choice);
            let skip = choice.skips.iter().any(|skip| is_drive(root, skip));
            choice.left_out.retain(|other| other != root);
            if skip {
                choice.left_out.push(root.into());
            }
            skip
        };
        if skip {
            self.index.leave_out(root);
        } else if self.index.add_drive(root).is_err() {
            Job::start(events::INDEX_SCAN).failed("no_thread");
        }
    }
}

/// Whether names of this drive may still be missing.
pub fn is_reading(drive: &DriveStatus) -> bool {
    drive.followed && (drive.scanning || !drive.online)
}

/// Whether `name`, such as "E:", means the drive at `root`.
pub fn is_drive(root: &Path, name: &str) -> bool {
    let short = |text: &str| text.trim_end_matches(['\\', '/']).to_ascii_lowercase();
    root.to_str().is_some_and(|root| short(root) == short(name))
}

/// The drives of this PC that are not elsewhere in the network.
pub fn find_drives(stopped: &dyn Fn() -> bool, found: &mut dyn FnMut(PathBuf)) {
    // A failure is logged there, and the next change tries again.
    let _ = list_drives(stopped, &mut |drive| {
        if matches!((drive.kind, &drive.state), (DriveKind::Fixed | DriveKind::Removable, DriveState::Ready(_))) {
            found(drive.root);
        }
    });
}
