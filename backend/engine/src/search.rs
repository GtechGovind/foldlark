//! Search over all drives, apps and Settings pages.

use std::{
    cmp::Reverse,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use backend_core::{
    items::{ItemKind, ItemPath},
    locks::lock,
    search::{Words, is_aside},
    settings::SearchWith,
};
use backend_index::{Results, search_folder};
use backend_system::{
    apps::{list_apps, load_app_icon},
    folders::long_path,
    signal::{Signal, wait_any},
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
    Cancel, Events, Running, Shared, answers,
    files::clock_offset,
    git::Git,
    index::Indexing,
    inside::{self, Reader},
    names,
    organise::Organise,
    session::{Session, find_drives},
    settings::SettingsStore,
    text_index::TextIndex,
    unignored::Unignored,
};

/// More than anyone reads. One more letter finds the rest.
pub(crate) const LIMIT: usize = 200;
/// Lists that follow the index look at it at most this often...
const REST: Duration = Duration::from_secs(2);
/// ...and for a large drive less often, so that it never takes more than one part in this many of the time.
const SHARE: u32 = 100;
/// Folders to choose from in a small list, and how many names they are looked for among.
const FOLDERS: usize = 40;
const AMONG: usize = 5_000;

/// The Ctrl K box.
#[derive(Clone)]
pub struct Search(Arc<Inner>);

struct Inner {
    started: AtomicBool,
    index: Indexing,
    apps: Mutex<Apps>,
    /// The user wants Windows Search to be asked first.
    asks_windows: AtomicBool,
    /// It did not answer the last time.
    is_windows_silent: AtomicBool,
    /// Looks inside files, and keeps the index of text.
    plugin: Arc<Plugin>,
    text_index: TextIndex,
    git: Git,
    /// Knows what has a tag.
    organise: Organise,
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

impl Answer {
    pub(crate) fn complete(Results { found, total }: Results) -> Self {
        Self { found, total, state: State::Complete, inside: None }
    }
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
            asks_windows: AtomicBool::new(false),
            is_windows_silent: AtomicBool::new(false),
            text_index: TextIndex::new(plugin.clone(), shared.data.clone()),
            plugin,
            git,
            organise: Organise::new(shared),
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

    /// Brings searching in line with the settings `index`, `index_skips`, `text_index`, `text_index_folders`,
    /// `search_ignored` and `search_with`. Call it when they change.
    /// Turning an index off frees its memory and ends its threads. Returns at once. Before [`Self::start`] nothing begins.
    pub fn follow(&self, settings: &SettingsStore) {
        let asks_windows = settings.read(|settings| settings.search_with == SearchWith::Windows);
        self.0.asks_windows.store(asks_windows, Ordering::Relaxed);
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

    /// Like [`Self::news`], and is also set as soon as something changed that the index does not know yet.
    pub(crate) fn early_news(&self) -> io::Result<Arc<Signal>> {
        self.0.index.news.next_early()
    }

    /// Calls `look` now, and again whenever the index has news, until it gives false or `cancel` stops. Sleeps while
    /// nothing changes, and rests between two looks.
    pub(crate) fn follow_news(&self, cancel: &Cancel, look: &mut dyn FnMut() -> bool) {
        let Ok(stop) = cancel.signal() else { return };
        loop {
            // Before the look, so that nothing falls between the two.
            let Ok(next) = self.news() else { return };
            let started = Instant::now();
            if !look() {
                return;
            }
            let rest = (started.elapsed() * SHARE).max(REST);
            if wait_any(&[stop.handle(), next.handle()], None) == Some(0) || stop.wait(rest) {
                return;
            }
        }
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
            let words = words.on_clock(clock_offset());
            let mut unignored = inner.unignored(cancel);
            if words.needs_files() {
                let reader = match inner.reader(LIMIT, &words, &scope) {
                    Ok(reader) => reader,
                    Err(code) => {
                        events.send(Err(code));
                        return;
                    }
                };
                return inside::find(&reader, &words, &scope, &mut unignored, events, cancel);
            }
            if !words.tags().is_empty() {
                let found = inner
                    .organise
                    .all()
                    .map(|now| names::with_tags(&now, &words, &scope, LIMIT, &mut unignored, cancel));
                if let Some(found) = found.map_err(|error| error.code()).transpose() {
                    events.send(found.map(Answer::complete));
                }
                return;
            }
            if inner.asks_windows.load(Ordering::Relaxed) && words.is_plain() {
                let answered = names::in_windows(&words, &scope, LIMIT, &mut unignored, cancel);
                inner.is_windows_silent.store(answered.is_err(), Ordering::Relaxed);
                match answered {
                    _ if cancel.is_stopped() => return,
                    Ok(results) if !results.found.is_empty() => {
                        events.send(Ok(Answer::complete(results)));
                        return;
                    }
                    // Where it knows nothing or does not answer, our own search goes on.
                    _ => {}
                }
            }
            match inner.index_for(&scope) {
                Some(session) => answers::from_index(&session, &words, &scope, &mut unignored, events, cancel),
                None => answers::from_folders(&words, &scope, &mut unignored, events, cancel),
            }
        })
    }

    /// The index when it can answer for `scope`.
    pub(crate) fn index_for(&self, scope: &Scope) -> Option<Arc<Session>> {
        self.0.index_for(scope)
    }

    /// Looks inside files and tells the best `limit` so far, again and again.
    pub(crate) fn inside(
        &self,
        words: &Words,
        scope: &Scope,
        limit: usize,
        cancel: &Cancel,
        tell: &mut dyn FnMut(&Answer),
    ) -> Result<(), &'static str> {
        let reader = self.0.reader(limit, words, scope)?;
        inside::each(&reader, words, scope, &mut self.unignored(cancel), cancel, tell)
    }

    /// Leaves out what Git ignores, when the user wants that.
    pub(crate) fn unignored<'a>(&self, cancel: &'a Cancel) -> Unignored<'a> {
        self.0.unignored(cancel)
    }

    /// Items with the tags in `words`, best first.
    pub(crate) fn with_tags(
        &self,
        words: &Words,
        scope: &Scope,
        limit: usize,
        cancel: &Cancel,
    ) -> Result<Option<Results>, &'static str> {
        let now = self.0.organise.all().map_err(|error| error.code())?;
        Ok(names::with_tags(&now, words, scope, limit, &mut self.unignored(cancel), cancel))
    }

    /// The user wants Windows Search to answer, and it did not the last time.
    pub fn is_windows_silent(&self) -> bool {
        self.0.asks_windows.load(Ordering::Relaxed) && self.0.is_windows_silent.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub(crate) fn index(&self) -> &Indexing {
        &self.0.index
    }

    /// Finds folders everywhere, best first, and hidden ones and those of Windows at the end. Each answer replaces the one before. Drop the job when the words change.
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
                    results.found.sort_by_key(|found| is_aside(found.rank));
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
                    best.sort_unstable_by_key(|found| (is_aside(found.rank), Reverse(found.rank)));
                    best.truncate(FOLDERS);
                    // Those at the end wait, or they would fill the list until better ones are found.
                    let first = best.partition_point(|found| !is_aside(found.rank));
                    if first > 0 {
                        events.send(paths(&best[..first]));
                    }
                });
            }
            events.send(paths(&best));
        })
    }

    /// The apps known so far.
    pub fn apps(&self) -> Apps {
        lock(&self.0.apps).clone()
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
    fn reader(&self, limit: usize, words: &Words, scope: &Scope) -> Result<Reader<'_>, &'static str> {
        let only = match words.tags() {
            [] => None,
            _ => {
                let now = self.organise.all().map_err(|error| error.code())?;
                Some(names::tagged(&now, words, scope))
            }
        };
        Ok(Reader { plugin: &self.plugin, index: &self.text_index, limit, only })
    }

    fn unignored<'a>(&self, cancel: &'a Cancel) -> Unignored<'a> {
        let finds_ignored = self.finds_ignored.load(Ordering::Relaxed);
        Unignored::new((!finds_ignored).then(|| self.git.clone()), cancel)
    }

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
        *lock(&self.apps) = apps.clone();
        Ok(Some(apps))
    }
}

/// A link to another folder. Waits for the disk.
fn is_link(folder: &Path) -> bool {
    let found = long_path(folder).ok().and_then(|path| fs::symlink_metadata(path).ok());
    found.is_some_and(|found| found.file_type().is_symlink())
}

#[cfg(test)]
#[path = "../tests/unit/search.rs"]
mod tests;
