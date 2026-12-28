//! Tags, notes and collections: changes them, tells every window, and finds items that other programs moved.
//!
//! They are kept in memory, because every row on screen asks for them. The database is read once and after each change.

use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{Arc, MutexGuard, PoisonError},
    thread,
};

use async_channel::{Receiver, Sender};
use backend_core::{
    logs::{Job, events},
    navigation::{Place, is_remote},
    organise::{Identity, List, ListId, MarkId, Marked, Organised, check_name, check_note},
    store::{Store, StoreError, ToMark},
};
use backend_system::folders::{Known, Whereabouts, find_by_identity, identify, read_item};

use crate::{
    Events, Running, Shared,
    files::{Files, FolderEvent, Gather, InBin, Look, OpenFolder, Refresher},
    operations::drive_is_there,
    saved::Saved,
    search::Search,
    views::Views,
};

/// Items of a list that are shown together.
const BATCH: usize = 100;

type Answer<T> = Result<T, &'static str>;

/// Tags, notes and collections.
#[derive(Clone)]
pub struct Organise {
    shared: Shared,
}

#[derive(Default)]
pub struct Memory {
    is_loaded: bool,
    now: Arc<Organised>,
    listeners: Vec<Sender<Arc<Organised>>>,
    open: Vec<Refresher>,
    /// A look at the disk is under way.
    is_checking: bool,
}

impl Organise {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self { shared: shared.clone() }
    }

    /// Everything as it is now. Empty until it was read, see [`Self::watch`].
    pub fn now(&self) -> Arc<Organised> {
        self.memory().now.clone()
    }

    /// Sends everything once it is read, and again after every change.
    pub fn watch(&self) -> Receiver<Arc<Organised>> {
        let (sender, receiver) = async_channel::unbounded();
        let mut memory = self.memory();
        if memory.is_loaded {
            // The channel is new and has no limit, so this cannot fail.
            let _ = sender.try_send(memory.now.clone());
        }
        memory.listeners.push(sender);
        drop(memory);
        self.check();
        receiver
    }

    /// Looks in the background whether marked items were moved, deleted or brought back by other programs.
    /// Call it when a window comes to the front. While one look is under way, another does nothing.
    pub fn check(&self) {
        if std::mem::replace(&mut self.memory().is_checking, true) {
            return;
        }
        let this = self.clone();
        let started = thread::Builder::new().name("marks".into()).spawn(move || {
            // A failure is logged by the store. The marks stay as they were, and the next look tries again.
            // Another window may be a program of its own, so the database is read again.
            let _ = this.reload().and_then(|()| this.find_moved());
            this.memory().is_checking = false;
        });
        if started.is_err() {
            self.memory().is_checking = false;
        }
    }

    /// Puts items in a tag or a collection, or takes them out.
    pub fn mark(&self, items: Vec<PathBuf>, list: ListId, on: bool) -> io::Result<Running<Answer<()>>> {
        self.change(move |store, _| Ok(store.mark(&to_mark(items)?, list, on)?))
    }

    /// Adds a list when its id is [`ListId::NEW`], or changes it, and puts `items` in it.
    pub fn save_list(&self, list: List, items: Vec<PathBuf>) -> io::Result<Running<Answer<ListId>>> {
        self.change(move |store, now| {
            let name = check_name(&list.name, list.kind, Some(list.id), &now.lists).map_err(|error| error.code())?;
            let id = store.save_list(&List { name, ..list })?;
            store.mark(&to_mark(items)?, id, true)?;
            Ok(id)
        })
    }

    /// Removes a tag or a collection. The items in it stay where they are.
    pub fn remove_list(&self, list: ListId) -> io::Result<Running<Answer<()>>> {
        self.change(move |store, _| Ok(store.remove_list(list)?))
    }

    /// Saves a note about one item. An empty one removes it.
    pub fn save_note(&self, item: PathBuf, note: String) -> io::Result<Running<Answer<()>>> {
        self.change(move |store, _| {
            let note = check_note(&note).map_err(|_| "note_too_long")?;
            let Some(item) = to_mark(vec![item])?.pop() else { return Err("not_found".into()) };
            Ok(store.save_note(&item, note)?)
        })
    }

    /// Opens a list like a folder. It changes by itself when something is added to it or taken out.
    pub(crate) fn open(
        &self,
        list: ListId,
        look: Look,
        views: Option<Views>,
        files: &Files,
        search: &Search,
    ) -> io::Result<(Running<FolderEvent>, OpenFolder)> {
        let this = self.clone();
        let saved = Saved::new(search.clone());
        let found = saved.clone();
        let gather: Gather = Box::new(move |cancel, on_batch| {
            this.load().map_err(|error| error.code())?;
            let now = this.now();
            let open = now.list(list).ok_or("list_removed")?;
            if let Some(search) = &open.search {
                return found.gather(search, cancel, on_batch);
            }
            let mut items = Vec::new();
            let mut places = Vec::new();
            for one in now.items_of(list) {
                if cancel.is_stopped() {
                    return Ok(());
                }
                // One on a drive that is not here now comes back with its drive.
                if let Ok(item) = read_item(&one.path) {
                    items.push(item);
                    places.push(InBin { path: one.path.clone(), original: one.path.clone() });
                }
                if items.len() == BATCH {
                    on_batch(std::mem::take(&mut items), std::mem::take(&mut places));
                }
            }
            on_batch(items, places);
            Ok(())
        });
        let (running, folder) = files.open_with(&Place::List(list), look, views, Some(gather))?;
        // It was made just now, so nothing is in it yet.
        let _ = saved.refresher.set(folder.refresher());
        self.memory().open.push(folder.refresher());
        Ok((running, folder))
    }

    /// File work of our own has ended, and the journal may have moved marks along.
    pub(crate) fn work_ended(&self) {
        let memory = self.memory();
        if memory.is_loaded && !memory.now.marked.is_empty() {
            drop(memory);
            // It is logged by the store, and the next change reads it again.
            let _ = if self.shared.follows_marks() { self.reload() } else { self.find_moved() };
        }
    }

    /// Changes the database, then tells everyone. The answer comes after they were told.
    fn change<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Store, &Organised) -> Result<T, Problem> + Send + 'static,
    ) -> io::Result<Running<Answer<T>>> {
        let this = self.clone();
        Running::start("organise", move |events: &Events<Answer<T>>, _| {
            let job = Job::start(events::TAG_CHANGE);
            let changed = this.load().map_err(Problem::from).and_then(|()| {
                let now = this.now();
                let done = this.shared.with_marks(|store| work(store, &now))??;
                this.reload()?;
                Ok(done)
            });
            match &changed {
                Ok(_) => job.done(None),
                Err(Problem(code)) => job.failed(code),
            }
            events.send(changed.map_err(|Problem(code)| code));
        })
    }

    fn load(&self) -> Result<(), StoreError> {
        if self.memory().is_loaded { Ok(()) } else { self.reload() }
    }

    fn reload(&self) -> Result<(), StoreError> {
        self.shared.with_marks(|store| {
            let now = Arc::new(store.organised()?);
            // Still holding the database, so that an older answer can never replace a newer one.
            let mut memory = self.memory();
            if !memory.is_loaded || memory.now != now {
                memory.tell(now);
            }
            Ok(())
        })?
    }

    /// Finds each marked item again by the number Windows gave it.
    fn find_moved(&self) -> Result<(), StoreError> {
        let now = self.now();
        let owners: HashMap<Identity, MarkId> =
            now.marked.iter().filter_map(|one| Some((one.identity?, one.id))).collect();
        let changed: Vec<(Marked, Marked)> = now
            .marked
            .iter()
            .filter_map(|one| {
                let found = locate(one, &owners);
                (found != *one).then(|| (one.clone(), found))
            })
            .collect();
        if changed.is_empty() {
            return Ok(());
        }
        self.shared.with_marks(|store| store.found_marked(&changed))??;
        self.reload()
    }

    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.shared.organised.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Memory {
    fn tell(&mut self, now: Arc<Organised>) {
        (self.now, self.is_loaded) = (now, true);
        let now = &self.now;
        self.listeners.retain(|listener| listener.try_send(now.clone()).is_ok());
        self.open.retain(Refresher::refresh);
    }
}

/// Why something was not saved, as a short fixed code.
struct Problem(&'static str);

impl From<StoreError> for Problem {
    fn from(error: StoreError) -> Self {
        Self(error.code())
    }
}

impl From<&'static str> for Problem {
    fn from(code: &'static str) -> Self {
        Self(code)
    }
}

/// Items that are gone meanwhile are left out. Nobody could find those of a server or an archive again, so they
/// cannot be marked.
fn to_mark(items: Vec<PathBuf>) -> Result<Vec<ToMark>, &'static str> {
    let mut known = Vec::with_capacity(items.len());
    for path in items {
        if is_remote(&path) {
            return Err("on_a_server");
        }
        match identify(&path) {
            Ok(found) => known.push((path, found.kind, found.identity)),
            Err(_) if path.ancestors().skip(1).any(Path::is_file) => return Err("in_archive"),
            Err(_) => {}
        }
    }
    Ok(known)
}

/// Where a marked item is now. `owners` are the numbers of all marked items.
fn locate(one: &Marked, owners: &HashMap<Identity, MarkId>) -> Marked {
    let here = identify(&one.path).ok().filter(|here| here.kind == one.kind);
    let is_it = |here: &Known| here.identity.is_some() && here.identity == one.identity;
    if here.as_ref().is_some_and(is_it) {
        return Marked { is_gone: false, ..one.clone() };
    }
    if here.is_none() && !drive_is_there(&one.path) {
        return one.clone();
    }
    match one.identity.map_or(Whereabouts::Unknown, |identity| find_by_identity(identity, &one.path)) {
        Whereabouts::At(path) => return Marked { path, is_gone: false, ..one.clone() },
        Whereabouts::InRecycleBin => return Marked { is_gone: true, ..one.clone() },
        Whereabouts::Unknown => {}
    }
    match here {
        // Many programs save by writing a new file and giving it the old name. An item that has marks itself is not it.
        Some(Known { identity, .. })
            if identity.is_none_or(|number| owners.get(&number).is_none_or(|owner| *owner == one.id)) =>
        {
            Marked { identity, is_gone: false, ..one.clone() }
        }
        _ => Marked { is_gone: true, ..one.clone() },
    }
}

/// Whether every one of `items` is in this list, for the check mark beside a tag.
pub fn all_have(now: &Organised, items: &[PathBuf], list: ListId) -> bool {
    let has = |path: &PathBuf| now.of(path).is_some_and(|marks| marks.lists.contains(&list));
    !items.is_empty() && items.iter().all(has)
}

#[cfg(test)]
#[path = "../tests/unit/organise.rs"]
mod tests;
