//! Folders on other PCs: their last known lists, and letting go of a network drive.

use std::{
    collections::VecDeque,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak, mpsc},
    thread,
    time::{Duration, Instant},
};

use backend_core::items::Item;

use crate::Cancel;

/// Lists that are kept, the newest ones. They are only in memory and go with the app.
const MOST_LISTS: usize = 32;
/// Items in all of them together, about 20 MB.
const MOST_ITEMS: usize = 200_000;
/// A silent PC may hold a watch longer. Windows then says that the drive is in use.
const LET_GO_LIMIT: Duration = Duration::from_secs(1);

/// What the engine remembers about folders on other PCs.
#[derive(Clone, Default)]
pub(crate) struct Far(Arc<Mutex<Known>>);

#[derive(Default)]
struct Known {
    /// The newest one is last.
    lists: VecDeque<(String, Arc<Vec<Item>>)>,
    watches: Vec<Watched>,
}

/// A folder that is open and followed.
struct Watched {
    folder: String,
    stop: Cancel,
    /// Gone when Windows no longer has the folder open for us.
    alive: Weak<()>,
    /// Makes the page that shows it read it again.
    look_again: Box<dyn Fn() + Send>,
}

/// Folders that were let go. Dropping it makes them look again.
pub(crate) struct LetGo(Vec<Watched>);

impl Far {
    fn lock(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn remember(&self, folder: &Path, items: &Arc<Vec<Item>>) {
        let folder = key(folder);
        let mut known = self.lock();
        known.lists.retain(|(other, _)| *other != folder);
        known.lists.push_back((folder, items.clone()));
        while known.lists.len() > MOST_LISTS
            || known.lists.len() > 1 && known.lists.iter().map(|(_, items)| items.len()).sum::<usize>() > MOST_ITEMS
        {
            known.lists.pop_front();
        }
    }

    pub fn last_list(&self, folder: &Path) -> Option<Arc<Vec<Item>>> {
        let folder = key(folder);
        self.lock().lists.iter().find(|(other, _)| *other == folder).map(|(_, items)| items.clone())
    }

    /// `look_again` is called when the folder was let go and the drive may be back. The answer must live as long as
    /// the folder is open.
    pub fn watches(&self, folder: &Path, stop: &Cancel, look_again: impl Fn() + Send + 'static) -> Arc<()> {
        let alive = Arc::new(());
        let mut known = self.lock();
        known.watches.retain(|watch| watch.alive.strong_count() > 0);
        known.watches.push(Watched {
            folder: key(folder),
            stop: stop.clone(),
            alive: Arc::downgrade(&alive),
            look_again: Box::new(look_again),
        });
        alive
    }

    /// Closes all folders of ours below `root` and waits for that.
    pub fn let_go(&self, root: &Path) -> LetGo {
        let root = key(root);
        let mut known = self.lock();
        let below = |watch: &mut Watched| watch.folder.starts_with(&root);
        let watches: Vec<Watched> = known.watches.extract_if(.., below).collect();
        drop(known);
        watches.iter().for_each(|watch| watch.stop.stop());
        let started = Instant::now();
        while watches.iter().any(|watch| watch.alive.strong_count() > 0) && started.elapsed() < LET_GO_LIMIT {
            thread::sleep(Duration::from_millis(5));
        }
        LetGo(watches)
    }

    /// The same letter may stand for another place later.
    pub fn forget(&self, root: &Path) {
        let root = key(root);
        self.lock().lists.retain(|(folder, _)| !folder.starts_with(&root));
    }
}

impl Drop for LetGo {
    fn drop(&mut self) {
        self.0.iter().for_each(|watch| (watch.look_again)());
    }
}

/// Windows takes large and small letters as the same.
fn key(folder: &Path) -> String {
    folder.to_string_lossy().to_lowercase()
}

/// Runs `work` on a thread of its own and waits no longer than `limit`. A silent PC may hold the thread for minutes.
pub(crate) fn within<T: Send + 'static>(limit: Duration, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (sender, answer) = mpsc::channel();
    // When it took too long, nobody waits for the answer any more.
    let work = move || _ = sender.send(work());
    thread::Builder::new().name("far question".into()).spawn(work).ok()?;
    answer.recv_timeout(limit).ok()
}

#[cfg(test)]
#[path = "../tests/unit/far.rs"]
mod tests;
