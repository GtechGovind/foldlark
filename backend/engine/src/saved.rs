//! A saved search that is open: it lists what its words find now, and follows what the index hears.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use backend_core::{
    items::Item,
    locks::lock,
    logs::{Job, events},
    organise::LookFor,
    search::Words,
};
use backend_index::{Found, Results, Scope};
use backend_system::signal::wait_any;

use crate::{
    Cancel,
    files::{InBin, OnBatch, Refresher, clock_offset},
    names,
    search::Search,
    session::Session,
};

/// More than anyone looks through. A narrower search shows the rest.
const MOST: usize = 5_000;
/// The rest between two looks at the index. It needs as long itself to hear of a change.
const EVERY: Duration = Duration::from_secs(2);
/// After the app has started, the names take a moment to load.
const WAIT_FOR_NAMES: Duration = Duration::from_secs(5);

/// One open saved search. Dropping it ends its thread.
pub(crate) struct Saved {
    search: Search,
    /// Set once the list is open.
    pub refresher: OnceLock<Refresher>,
    /// What is on screen.
    shown: Mutex<HashMap<PathBuf, Item>>,
    /// Found while following, for the list that is asked to read again.
    next: Mutex<Option<Vec<Found>>>,
    is_followed: AtomicBool,
    closed: Cancel,
}

impl Saved {
    pub fn new(search: Search) -> Arc<Self> {
        Arc::new(Self {
            search,
            refresher: OnceLock::new(),
            shown: Mutex::default(),
            next: Mutex::default(),
            is_followed: AtomicBool::new(false),
            closed: Cancel::default(),
        })
    }

    /// Gives out what the words find now.
    pub fn gather(self: &Arc<Self>, what: &LookFor, cancel: &Cancel, on_batch: OnBatch) -> Result<(), &'static str> {
        let job = Job::start(events::SEARCH_SAVED);
        let mut count = 0;
        let mut give = |found: Vec<Found>| {
            count += found.len() as u64;
            let (items, places) = found.into_iter().map(|found| (found.item, place(found.path))).unzip();
            on_batch(items, places);
        };
        let result = self.find(what, cancel, &mut give);
        match result {
            Err(code) => job.failed(code),
            Ok(()) if !cancel.is_stopped() => job.done(Some(count)),
            // Dropping the job logs that it was cancelled.
            Ok(()) => {}
        }
        result
    }

    fn find(
        self: &Arc<Self>,
        what: &LookFor,
        cancel: &Cancel,
        give: &mut dyn FnMut(Vec<Found>),
    ) -> Result<(), &'static str> {
        let words = Words::parse(&what.words).ok_or("no_words")?.on_clock(clock_offset());
        let scope = what.folder.clone().map_or(Scope::Everywhere, Scope::Below);
        if words.needs_files() {
            return self.read_files(&words, &scope, cancel, give);
        }
        if !words.tags().is_empty() {
            // Every open list is read again when a tag changes, so nothing has to be followed here.
            if let Some(results) = self.search.with_tags(&words, &scope, MOST, cancel)? {
                give(results.found);
            }
            return Ok(());
        }
        self.follow(&words, &scope);
        let Some(session) = self.search.index_for(&scope) else {
            lock(&self.shown).clear();
            let mut room = MOST;
            let mut unignored = self.search.unignored(cancel);
            return names::in_folders(&words, &scope, &mut unignored, &|| cancel.is_stopped(), &mut |mut found| {
                found.truncate(room);
                room -= found.len();
                lock(&self.shown).extend(as_map(&found));
                give(found);
            });
        };
        let found = match lock(&self.next).take() {
            Some(found) => found,
            None => {
                let stop = cancel.signal().map_err(|_| "no_thread")?;
                let mut waited = Duration::ZERO;
                while !has_names(&session) && session.is_reading() && waited < WAIT_FOR_NAMES {
                    let step = Duration::from_millis(50);
                    if stop.wait(step) {
                        return Ok(());
                    }
                    waited += step;
                }
                let Some(found) = self.look(&session, &words, &scope, cancel)? else { return Ok(()) };
                found.found
            }
        };
        *lock(&self.shown) = as_map(&found);
        give(found);
        Ok(())
    }

    fn look(
        &self,
        session: &Session,
        words: &Words,
        scope: &Scope,
        cancel: &Cancel,
    ) -> Result<Option<Results>, &'static str> {
        names::in_index(session, words, scope, MOST, &mut self.search.unignored(cancel), cancel)
    }

    /// Nobody hears when the text in a file changes, so this list is as it was until it is read again.
    fn read_files(
        &self,
        words: &Words,
        scope: &Scope,
        cancel: &Cancel,
        give: &mut dyn FnMut(Vec<Found>),
    ) -> Result<(), &'static str> {
        let mut given = HashSet::new();
        self.search.inside(words, scope, MOST, cancel, &mut |answer| {
            let new = answer.found.iter().filter(|found| given.insert(found.path.clone())).cloned();
            give(new.collect());
        })
    }

    /// Asks the list to read again whenever the words find something else.
    fn follow(self: &Arc<Self>, words: &Words, scope: &Scope) {
        if self.is_followed.swap(true, Ordering::Relaxed) {
            return;
        }
        let (this, search, words, scope) = (Arc::downgrade(self), self.search.clone(), words.clone(), scope.clone());
        let started = self.closed.signal().and_then(|closed| {
            thread::Builder::new().name("saved-search".into()).spawn(move || {
                let mut seen = None;
                while !closed.wait(EVERY) {
                    // Before the look, so that nothing falls between the two.
                    let Ok(news) = search.early_news() else { return };
                    if !look_again(&this, &words, &scope, &mut seen) {
                        return;
                    }
                    // While the index is behind, looking makes it hurry.
                    let is_behind = search.index_for(&scope).is_some_and(|session| session.index.is_behind());
                    wait_any(&[closed.handle(), news.handle()], is_behind.then_some(Duration::ZERO));
                }
            })
        });
        // Without a thread the list is as it was when it was opened, and reading it again asks for one more.
        if started.is_err() {
            self.is_followed.store(false, Ordering::Relaxed);
        }
    }
}

impl Drop for Saved {
    fn drop(&mut self) {
        self.closed.stop();
    }
}

/// `seen` is the state of the index at the last look. False when the list was closed.
fn look_again(this: &Weak<Saved>, words: &Words, scope: &Scope, seen: &mut Option<u64>) -> bool {
    let Some(this) = this.upgrade() else { return false };
    // Turned off, still reading, or its drive is away.
    let Some(session) = this.search.index_for(scope) else { return true };
    let now = Some(session.index.version());
    if *seen == now && !session.index.is_behind() {
        return true;
    }
    *seen = now;
    let Ok(Some(results)) = this.look(&session, words, scope, &Cancel::default()) else { return true };
    if *lock(&this.shown) == as_map(&results.found) {
        return true;
    }
    *lock(&this.next) = Some(results.found);
    this.refresher.get().is_none_or(Refresher::refresh)
}

fn has_names(session: &Session) -> bool {
    session.index.status().iter().any(|drive| drive.online)
}

fn as_map(found: &[Found]) -> HashMap<PathBuf, Item> {
    found.iter().map(|found| (found.path.clone(), found.item.clone())).collect()
}

fn place(path: PathBuf) -> InBin {
    InBin { original: path.clone(), path }
}

#[cfg(test)]
#[path = "../tests/unit/saved.rs"]
mod tests;
