//! Search over all drives, apps and Settings pages.

use std::{
    cmp::Reverse,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, SystemTime},
};

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    search::{Filter, Words, rank, small_letter},
};
use backend_index::search_folder;
use backend_system::{
    apps::{list_apps, load_app_icon},
    folders::{list_folder, long_path},
    signal::Signal,
};
use plugin_api::Plugin;

pub use crate::index::{IndexDrive, IndexInfo, IndexState};
pub use crate::{
    inside::InsideFiles,
    text_index::{TextIndexInfo, TextIndexState},
};
pub use backend_index::{Explore, Explored, Found, KindShare, Scope};
pub use backend_system::{
    apps::{App, SETTINGS_PAGES, SettingsPage},
    media::Pixels,
};

use crate::{
    Cancel, Events, Running, Shared,
    git::Git,
    index::Indexing,
    inside,
    session::{Session, find_drives},
    settings::SettingsStore,
    text_index::TextIndex,
    unignored::Unignored,
};

/// More than anyone reads. One more letter finds the rest.
pub(crate) const LIMIT: usize = 200;
/// Folders to choose from in a small list, and how many names they are looked for among.
const FOLDERS: usize = 40;
const AMONG: usize = 5_000;
/// While drives are being read, new names are looked for this often.
const LOOK_AGAIN: Duration = Duration::from_secs(1);
/// The same before the first names are there, which takes a moment when the saved ones are loaded.
const LOOK_SOON: Duration = Duration::from_millis(50);

/// The Ctrl K box.
#[derive(Clone)]
pub struct Search(Arc<Inner>);

struct Inner {
    started: AtomicBool,
    index: Indexing,
    apps: Mutex<Apps>,
    /// Looks inside files, and keeps the index of text.
    plugin: Arc<Plugin>,
    text_index: TextIndex,
    git: Git,
    /// Files that Git ignores are found too.
    finds_ignored: AtomicBool,
}

/// The installed apps, in order of name.
pub type Apps = Arc<[App]>;

/// The best files and folders so far, best first. Each answer replaces the one before.
#[derive(Clone, Debug)]
pub struct Answer {
    pub found: Vec<Found>,
    /// How many names matched in all.
    pub total: usize,
    pub state: State,
    /// Only when files were opened to look inside them.
    pub inside: Option<InsideFiles>,
}

/// Whether more may come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Complete,
    /// The index is still being built.
    ReadingDrives,
    /// Without the index, folders are searched one by one.
    ReadingFolders,
    /// Files are opened one by one to look inside them.
    ReadingFiles,
}

pub(crate) type Send<'a> = &'a Events<Result<Answer, &'static str>>;

impl Search {
    pub(crate) fn new(shared: &Shared, git: Git) -> Self {
        Self::with_plugin(shared, git, Plugin::new("text-index", &shared.data))
    }

    pub(crate) fn with_plugin(shared: &Shared, git: Git, plugin: Plugin) -> Self {
        let plugin = Arc::new(plugin);
        Self(Arc::new(Inner {
            started: AtomicBool::new(false),
            index: Indexing::new(&shared.data.join("index")),
            apps: Mutex::default(),
            text_index: TextIndex::new(plugin.clone(), shared.data.clone()),
            plugin,
            git,
            finds_ignored: AtomicBool::new(true),
        }))
    }

    /// Loads the apps and, when the settings want it, starts the index a few seconds later.
    /// Returns at once. Call it after the first frame. Later calls do nothing.
    pub fn start(&self, settings: &SettingsStore) {
        if self.0.started.swap(true, Ordering::Relaxed) {
            return;
        }
        let inner = self.0.clone();
        // On its own thread, so the index does not wait for it.
        // Opening the box lists them again, and tells the user when that fails.
        let _ = thread::Builder::new().name("apps".into()).spawn(move || inner.load_apps(&|| false));
        self.follow(settings);
        if !self.has_index() {
            self.0.index.measure();
        }
    }

    /// Brings searching in line with the settings `index`, `index_skips`, `text_index`, `text_index_folders` and
    /// `search_ignored`. Call it when they change.
    /// Turning an index off frees its memory and ends its threads. Returns at once. Before [`Self::start`] nothing begins.
    pub fn follow(&self, settings: &SettingsStore) {
        self.0.finds_ignored.store(settings.read(|settings| settings.search_ignored), Ordering::Relaxed);
        if !self.0.started.load(Ordering::Relaxed) {
            return;
        }
        let (on, skips) = settings.read(|settings| (settings.index, settings.index_skips.clone()));
        self.0.index.follow(on, skips);
        settings.read(|settings| self.0.text_index.follow(settings.text_index, &settings.text_index_folders));
    }

    /// How the index is doing. Cheap, and never waits.
    pub fn info(&self) -> IndexInfo {
        self.0.index.info()
    }

    /// Reads every drive anew in the background. An error when the index is off.
    pub fn rebuild(&self) -> io::Result<()> {
        self.0.index.rebuild()
    }

    /// Deletes the saved names in the background. An error while the index is on.
    pub fn forget(&self) -> io::Result<()> {
        self.0.index.forget()
    }

    /// How the index of text is doing. Cheap, and never waits.
    pub fn text_index_info(&self) -> TextIndexInfo {
        self.0.text_index.info()
    }

    /// Turns the index of text off and deletes it, both in the background. Change the setting before.
    pub fn forget_text(&self) {
        self.0.text_index.forget();
    }

    /// What the index knows about all drives, at most 200 rows. The error is a short code.
    pub fn explore(&self, view: Explore) -> io::Result<Running<Result<Explored, &'static str>>> {
        let inner = self.0.clone();
        Running::start("explore", move |events, cancel| {
            let Some(session) = inner.index.session() else {
                events.send(Err("index_is_off"));
                return;
            };
            if let Some(explored) = session.index.explore(view, LIMIT, &|| cancel.is_stopped()) {
                events.send(Ok(explored));
            }
        })
    }

    /// Is set when names, sizes or drives of the index change after this call.
    pub(crate) fn news(&self) -> io::Result<Arc<Signal>> {
        self.0.index.news.next()
    }

    /// Ends all work of the index on a drive that is to be ejected. Its names are saved.
    pub(crate) fn let_go(&self, root: &std::path::Path) {
        if let Some(session) = self.session() {
            session.index.remove_drive(root);
        }
    }

    /// Asks for the drives again, because one that was let go of is still here.
    pub(crate) fn look_at_drives(&self) {
        if let Some(session) = self.session() {
            session.ask_drives();
        }
    }

    #[cfg(test)]
    pub(crate) fn index(&self) -> &Indexing {
        &self.0.index
    }

    pub(crate) fn session(&self) -> Option<Arc<Session>> {
        self.0.index.session()
    }

    /// Whether searching everywhere is fast.
    pub fn has_index(&self) -> bool {
        self.0.index.session().is_some()
    }

    /// Saves the names and ends the index. This waits for the disk, so call it from a worker when the app closes.
    pub fn close(&self) {
        self.0.text_index.close();
        self.0.index.close();
    }

    /// Finds files and folders, by name or by what is inside when the words ask for that. Drop the job when the words change.
    pub fn files(&self, words: Words, scope: Scope) -> io::Result<Running<Result<Answer, &'static str>>> {
        let inner = self.0.clone();
        Running::start("search", move |events, cancel| {
            let finds_ignored = inner.finds_ignored.load(Ordering::Relaxed);
            let mut unignored = Unignored::new((!finds_ignored).then(|| inner.git.clone()), cancel);
            match inner.index_for(&scope) {
                _ if words.needs_files() => {
                    inside::find(&inner.plugin, &inner.text_index, &words, &scope, &mut unignored, events, cancel);
                }
                Some(session) => search_index(&session, &words, &scope, &mut unignored, events, cancel),
                None => search_live(&words, &scope, &mut unignored, events, cancel),
            }
        })
    }

    /// Finds folders everywhere, best first. Each answer replaces the one before. Drop the job when the words change.
    pub fn folders(&self, words: Words) -> io::Result<Running<Vec<ItemPath>>> {
        let inner = self.0.clone();
        Running::start("find folders", move |events, cancel| {
            let stopped = || cancel.is_stopped();
            let is_folder = |found: &Found| found.item.kind == ItemKind::Folder;
            let paths = |found: &[Found]| found.iter().take(FOLDERS).map(|found| found.path.clone()).collect();
            if let Some(session) = inner.index_for(&Scope::Everywhere) {
                // Files with the same words come between them, so it looks at many names.
                if let Some(mut results) = session.index.search(&words, &Scope::Everywhere, AMONG, &stopped) {
                    results.found.retain(is_folder);
                    events.send(paths(&results.found));
                }
                return;
            }
            let mut best = Vec::new();
            let mut drives = Vec::new();
            find_drives(&stopped, &mut |drive| drives.push(drive));
            for drive in drives {
                // A drive that cannot be read must not hide the others. It is logged there.
                let _ = search_folder(&drive, &words, &stopped, &mut |batch: Vec<Found>| {
                    best.extend(batch.into_iter().filter(is_folder));
                    best.sort_unstable_by_key(|found| Reverse(found.rank));
                    best.truncate(FOLDERS);
                    events.send(paths(&best));
                });
            }
        })
    }

    /// The apps known so far.
    pub fn apps(&self) -> Apps {
        self.0.apps.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Lists the apps again, so that new ones come and removed ones go.
    pub fn load_apps(&self) -> io::Result<Running<Result<Apps, &'static str>>> {
        let inner = self.0.clone();
        Running::start("apps", move |events, cancel| {
            if let Some(apps) = inner.load_apps(&|| cancel.is_stopped()).transpose() {
                events.send(apps);
            }
        })
    }

    /// The icons of apps by their launch id, `None` for an app without one.
    pub fn app_icons(&self, launch_ids: Vec<String>, edge: u32) -> io::Result<Running<(String, Option<Pixels>)>> {
        Running::start("app-icons", move |events, cancel| {
            for id in launch_ids {
                let icon = load_app_icon(&id, edge).ok();
                if cancel.is_stopped() || !events.send((id, icon)) {
                    return;
                }
            }
        })
    }

    /// Sends whether a result still exists. One that is gone also leaves the index.
    pub fn still_there(&self, path: PathBuf) -> io::Result<Running<bool>> {
        let inner = self.0.clone();
        Running::start("still-there", move |events, _| {
            let found = fs::symlink_metadata(long_path(&path).unwrap_or_else(|_| path.clone()));
            // Any other error means it is there but closed to us. Opening it says why.
            let gone = found.is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
            if let (true, Some(session)) = (gone, inner.index.session()) {
                session.index.check(&path);
            }
            events.send(!gone);
        })
    }
}

impl Inner {
    /// The index when it can answer for `scope`. `None` means the folder must be read itself.
    fn index_for(&self, scope: &Scope) -> Option<Arc<Session>> {
        let session = self.index.session()?;
        session.hurry();
        let (Scope::Folder(folder) | Scope::Below(folder)) = scope else { return Some(session) };
        // While its drive is still being read, one folder is found faster and completely on the disk.
        let whole_drive = folder.parent().is_none() && matches!(scope, Scope::Below(_));
        let known = session.index.status().iter().any(|drive| {
            folder.starts_with(&drive.root) && drive.followed && (whole_drive || drive.online && !drive.scanning)
        });
        // The index does not go into links. A search that starts inside one must read the folder itself.
        (known && !folder.ancestors().any(is_link)).then_some(session)
    }

    /// `None` when `stopped` ended it early.
    fn load_apps(&self, stopped: &dyn Fn() -> bool) -> Result<Option<Apps>, &'static str> {
        let mut apps = Vec::new();
        list_apps(stopped, &mut |batch| apps.extend(batch)).map_err(|error| error.code())?;
        if stopped() {
            return Ok(None);
        }
        apps.sort_by_cached_key(|app| app.name.to_lowercase());
        let apps: Apps = apps.into();
        *self.apps.lock().unwrap_or_else(PoisonError::into_inner) = apps.clone();
        Ok(Some(apps))
    }
}

/// A link to another folder. Waits for the disk.
fn is_link(folder: &Path) -> bool {
    let found = long_path(folder).ok().and_then(|path| fs::symlink_metadata(path).ok());
    found.is_some_and(|found| found.file_type().is_symlink())
}

fn search_index(
    session: &Session,
    words: &Words,
    scope: &Scope,
    unignored: &mut Unignored,
    events: Send,
    cancel: &Cancel,
) {
    let Ok(stop) = cancel.signal() else { return };
    let mut looks_again = true;
    loop {
        // Asked before the search, so the last answer has every name.
        let reading = session.is_reading();
        // While nobody searches, the index lets changes wait. It catches up now, and then a second look finds them.
        let is_behind = looks_again && !reading && session.index.is_behind();
        looks_again &= !is_behind;
        let has_names = session.index.status().iter().any(|drive| drive.online);
        let search = |limit| session.index.search(words, scope, limit, &|| cancel.is_stopped());
        let Some(results) = unignored.best(LIMIT, search) else { return };
        let state = if reading { State::ReadingDrives } else { State::Complete };
        let answer = Answer { found: results.found, total: results.total, state, inside: None };
        if !events.send(Ok(answer))
            || !(reading || is_behind)
            || stop.wait(if has_names { LOOK_AGAIN } else { LOOK_SOON })
        {
            return;
        }
    }
}

/// Reads the folders themselves: with the index off, and on drives it does not cover.
fn search_live(words: &Words, scope: &Scope, unignored: &mut Unignored, events: Send, cancel: &Cancel) {
    let stopped = || cancel.is_stopped();
    let mut answer = Answer { found: Vec::new(), total: 0, state: State::ReadingFolders, inside: None };
    let mut add = |batch: Vec<Found>| {
        let batch = unignored.only(batch);
        if batch.is_empty() {
            return;
        }
        answer.total += batch.len();
        answer.found.extend(batch);
        answer.found.sort_unstable_by_key(|found| Reverse(found.rank));
        answer.found.truncate(LIMIT);
        // When nobody listens any more, `cancel` is set as well.
        events.send(Ok(answer.clone()));
    };
    let result = match scope {
        Scope::Folder(folder) => search_inside(folder, words, &stopped, &mut add),
        Scope::Below(folder) => {
            search_folder(folder, words, &stopped, &mut add).map(drop).map_err(|error| error.code())
        }
        Scope::Everywhere => {
            let mut drives = Vec::new();
            find_drives(&stopped, &mut |drive| drives.push(drive));
            for drive in drives {
                // One drive that cannot be read must not hide the others. It is logged there.
                let _ = search_folder(&drive, words, &stopped, &mut add);
            }
            Ok(())
        }
    };
    if !stopped() {
        answer.state = State::Complete;
        events.send(result.map(|()| answer));
    }
}

/// Searches only the items directly inside `folder`.
fn search_inside(
    folder: &Path,
    words: &Words,
    stopped: &dyn Fn() -> bool,
    found: &mut dyn FnMut(Vec<Found>),
) -> Result<(), &'static str> {
    let seconds = |time: Option<SystemTime>| {
        let since = time.and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok());
        since.map_or(0, |since| u32::try_from(since.as_secs()).unwrap_or(u32::MAX))
    };
    let (job, now) = (Job::start(events::SEARCH_RUN), seconds(Some(SystemTime::now())));
    let mut total = 0;
    let result = list_folder(folder, stopped, &mut |items| {
        let matches = items.into_iter().filter_map(|item| {
            let small: String = item.name.chars().map(small_letter).collect();
            let (place, modified) = (words.place(small.as_bytes())?, seconds(item.modified));
            let is_folder = item.kind == ItemKind::Folder;
            let fits = |filter: &Filter| filter.fits(small.as_bytes(), is_folder, item.size, modified, now);
            words.filter().is_none_or(fits).then_some(())?;
            let rank = rank(place, modified, 1, now, item.hidden);
            Some(Found { path: folder.join(&item.name), item, rank })
        });
        let matches: Vec<Found> = matches.collect();
        total += matches.len() as u64;
        if !matches.is_empty() {
            found(matches);
        }
    });
    match result {
        Ok(Some(_)) => job.done(Some(total)),
        // Dropping the job logs that it was cancelled.
        Ok(None) => {}
        Err(error) => {
            job.failed(error.code());
            return Err(error.code());
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/search.rs"]
mod tests;
