//! Search over all drives, apps and Settings pages.

use std::{
    cmp::Reverse,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, SystemTime},
};

use backend_core::{
    logs::{Job, events},
    search::{Words, rank, small_letter},
};
use backend_index::{Index, search_folder};
use backend_system::{
    apps::{list_apps, load_app_icon},
    drives::{DriveKind, DriveState, list_drives, watch_drives},
    folders::{list_folder, long_path},
};

pub use backend_index::{Found, Scope};
pub use backend_system::{
    apps::{App, SETTINGS_PAGES, SettingsPage},
    media::Pixels,
};

use crate::{Cancel, Events, Running, Shared, settings::SettingsStore};

/// More than anyone reads. One more letter finds the rest.
const LIMIT: usize = 200;
/// While drives are being read, new names are looked for this often.
const LOOK_AGAIN: Duration = Duration::from_secs(1);
/// How often a waiting worker checks whether to stop.
const CHECK: Duration = Duration::from_millis(20);

/// The Ctrl K box.
#[derive(Clone)]
pub struct Search(Arc<Inner>);

struct Inner {
    /// Where the index keeps its saved names.
    folder: PathBuf,
    started: AtomicBool,
    index: Mutex<Indexing>,
    apps: Mutex<Apps>,
}

#[derive(Clone)]
enum Indexing {
    Off,
    Starting,
    On(Arc<Index>),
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
}

/// Whether more may come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Complete,
    /// The index is still being built.
    ReadingDrives,
    /// Without the index, folders are searched one by one.
    ReadingFolders,
}

type Send<'a> = &'a Events<Result<Answer, &'static str>>;

impl Search {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self(Arc::new(Inner {
            folder: shared.data.join("index"),
            started: AtomicBool::new(false),
            index: Mutex::new(Indexing::Off),
            apps: Mutex::default(),
        }))
    }

    /// Loads the apps and starts the index, unless the setting "index" is false.
    /// Returns at once. Call it after the first frame. Later calls do nothing.
    pub fn start(&self, settings: &SettingsStore) {
        if self.0.started.swap(true, Ordering::Relaxed) {
            return;
        }
        let inner = self.0.clone();
        // On its own thread, so the index does not wait for it.
        // Opening the box lists them again, and tells the user when that fails.
        let _ = thread::Builder::new().name("apps".into()).spawn(move || inner.load_apps(&|| false));
        if !wants_index(settings) {
            return;
        }
        *self.0.index() = Indexing::Starting;
        let inner = Arc::downgrade(&self.0);
        let worker = thread::Builder::new().name("search-start".into()).spawn(move || {
            start_index(&inner);
            follow_drives(&inner);
        });
        if worker.is_err() {
            *self.0.index() = Indexing::Off;
            Job::start(events::INDEX_LOAD).failed("no_thread");
        }
    }

    /// Whether searching everywhere is fast.
    pub fn has_index(&self) -> bool {
        !matches!(*self.0.index(), Indexing::Off)
    }

    /// Saves the names and ends the index. This waits for the disk, so call it from a worker when the app closes.
    pub fn close(&self) {
        let index = std::mem::replace(&mut *self.0.index(), Indexing::Off);
        drop(index);
    }

    /// Finds files and folders. Drop the job when the words change.
    pub fn files(&self, words: Words, scope: Scope) -> io::Result<Running<Result<Answer, &'static str>>> {
        let inner = self.0.clone();
        Running::start("search", move |events, cancel| match inner.index_for(&scope, cancel) {
            Some(index) => search_index(&index, &words, &scope, events, cancel),
            None => search_live(&words, &scope, events, cancel),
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
            let index = inner.index().clone();
            if let (true, Indexing::On(index)) = (gone, index) {
                index.check(&path);
            }
            events.send(!gone);
        })
    }
}

impl Inner {
    fn index(&self) -> MutexGuard<'_, Indexing> {
        self.index.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The index when it can answer for `scope`. `None` means the folder must be read itself.
    fn index_for(&self, scope: &Scope, cancel: &Cancel) -> Option<Arc<Index>> {
        let index = loop {
            match self.index().clone() {
                Indexing::Off => return None,
                Indexing::On(index) => break index,
                Indexing::Starting if cancel.is_stopped() => return None,
                Indexing::Starting => {}
            }
            thread::sleep(CHECK);
        };
        let (Scope::Folder(folder) | Scope::Below(folder)) = scope else { return Some(index) };
        // While its drive is still being read, one folder is found faster and completely on the disk.
        let whole_drive = folder.parent().is_none() && matches!(scope, Scope::Below(_));
        let known = index.status().iter().any(|drive| {
            folder.starts_with(&drive.root) && drive.followed && (whole_drive || drive.online && !drive.scanning)
        });
        // The index does not go into links. A search that starts inside one must read the folder itself.
        (known && !folder.ancestors().any(is_link)).then_some(index)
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

fn wants_index(settings: &SettingsStore) -> bool {
    settings.read(|settings| settings.other.get("index").is_none_or(|on| *on != false))
}

fn start_index(inner: &Weak<Inner>) {
    let Some(inner) = inner.upgrade() else { return };
    let index = match Index::new(&inner.folder) {
        Ok(index) => Indexing::On(Arc::new(index)),
        Err(error) => {
            // Folders are searched live then.
            Job::start(events::INDEX_LOAD).failed(error.code());
            Indexing::Off
        }
    };
    let mut now = inner.index();
    // The app may have been closed in the meantime.
    if matches!(*now, Indexing::Starting) {
        *now = index;
    }
}

/// Adds each drive when it comes, until the engine is gone. The index notices by itself when one goes.
fn follow_drives(inner: &Weak<Inner>) {
    let ended = |inner: &Weak<Inner>| inner.strong_count() == 0;
    watch_drives(&|| ended(inner), &mut || {
        let inner = inner.clone();
        // On its own thread, because a sleeping drive takes long to answer.
        let worker = thread::Builder::new().name("index-drives".into()).spawn(move || {
            // A failure is logged there, and the next change tries again.
            let _ = list_drives(&|| ended(&inner), &mut |drive| {
                let here = matches!(drive.kind, DriveKind::Fixed | DriveKind::Removable);
                let index = inner.upgrade().map(|inner| inner.index().clone());
                if let (true, DriveState::Ready(_), Some(Indexing::On(index))) = (here, drive.state, index)
                    && let Err(error) = index.add_drive(&drive.root)
                {
                    Job::start(events::INDEX_SCAN).failed(error.code());
                }
            });
        });
        if worker.is_err() {
            Job::start(events::INDEX_SCAN).failed("no_thread");
        }
    });
}

fn search_index(index: &Index, words: &Words, scope: &Scope, events: Send, cancel: &Cancel) {
    loop {
        let drives = index.status();
        // Asked before the search, so the last answer has every name.
        let reading =
            drives.is_empty() || drives.iter().any(|drive| drive.followed && (drive.scanning || !drive.online));
        let Some(results) = index.search(words, scope, LIMIT, &|| cancel.is_stopped()) else { return };
        let state = if reading { State::ReadingDrives } else { State::Complete };
        let answer = Answer { found: results.found, total: results.total, state };
        if !events.send(Ok(answer)) || !reading {
            return;
        }
        for _ in 0..LOOK_AGAIN.as_millis() / CHECK.as_millis() {
            if cancel.is_stopped() {
                return;
            }
            thread::sleep(CHECK);
        }
    }
}

/// Reads the folders themselves: with the index off, and on drives it does not cover.
fn search_live(words: &Words, scope: &Scope, events: Send, cancel: &Cancel) {
    let stopped = || cancel.is_stopped();
    let mut answer = Answer { found: Vec::new(), total: 0, state: State::ReadingFolders };
    let mut add = |batch: Vec<Found>| {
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
            for drive in ready_drives(&stopped) {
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
            let rank = rank(words.place(small.as_bytes())?, seconds(item.modified), 1, now);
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

fn ready_drives(stopped: &dyn Fn() -> bool) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    // A failure is logged there.
    let _ = list_drives(stopped, &mut |drive| {
        if matches!((drive.kind, &drive.state), (DriveKind::Fixed | DriveKind::Removable, DriveState::Ready(_))) {
            roots.push(drive.root);
        }
    });
    roots
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;

    struct TestFolder(PathBuf);

    impl TestFolder {
        /// Holds "disk" with three files, one of them in a folder, and "data" for the engine.
        fn new(name: &str) -> (Self, Engine) {
            let folder = std::env::temp_dir().join(format!("engine-search-{name}-{}", std::process::id()));
            fs::create_dir_all(folder.join("disk/inner")).unwrap();
            fs::create_dir_all(folder.join("data")).unwrap();
            for file in ["report.txt", "old report.txt", "inner/report 2.txt"] {
                fs::write(folder.join("disk").join(file), "text").unwrap();
            }
            let engine = Engine::new(&folder.join("data"));
            (Self(folder), engine)
        }

        fn disk(&self) -> PathBuf {
            self.0.join("disk")
        }
    }

    impl Drop for TestFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn last(engine: &Engine, scope: Scope) -> Result<Vec<String>, &'static str> {
        let running = engine.search.files(Words::parse("report").unwrap(), scope).unwrap();
        let answer = std::iter::from_fn(|| running.next_blocking()).last().unwrap()?;
        assert_eq!(answer.state, State::Complete);
        assert_eq!(answer.total, answer.found.len());
        Ok(answer.found.into_iter().map(|found| found.item.name).collect())
    }

    fn wait_until(right: impl Fn() -> bool) {
        let started = std::time::Instant::now();
        while !right() {
            assert!(started.elapsed() < Duration::from_secs(10));
            thread::sleep(CHECK);
        }
    }

    #[test]
    fn without_the_index_the_folder_is_searched_live() {
        let (folder, engine) = TestFolder::new("live");
        let inside = last(&engine, Scope::Folder(folder.disk())).unwrap();
        assert_eq!(inside, ["report.txt", "old report.txt"], "best first, and nothing from below");
        let below = last(&engine, Scope::Below(folder.disk())).unwrap();
        assert_eq!(below, ["report.txt", "report 2.txt", "old report.txt"]);
        for scope in [Scope::Folder(folder.disk().join("gone")), Scope::Below(folder.disk().join("gone"))] {
            assert!(last(&engine, scope).is_err(), "a missing folder is an error, not an empty result");
        }
    }

    #[test]
    fn the_index_answers_while_drives_are_read_and_forgets_a_deleted_file() {
        let (folder, engine) = TestFolder::new("index");
        let index = Arc::new(Index::new(&folder.0.join("data/index")).unwrap());
        *engine.search.0.index() = Indexing::On(index.clone());
        let first = engine.search.files(Words::parse("report").unwrap(), Scope::Everywhere).unwrap();
        assert_eq!(first.next_blocking().unwrap().unwrap().state, State::ReadingDrives, "no drive is known yet");

        index.add_drive(&folder.disk()).unwrap();
        // The same job goes on until every name is there.
        let answer = std::iter::from_fn(|| first.next_blocking()).last().unwrap().unwrap();
        assert_eq!(answer.state, State::Complete);
        let names = || last(&engine, Scope::Everywhere).unwrap();
        wait_until(|| names().len() == 3);
        assert_eq!(last(&engine, Scope::Folder(folder.disk())).unwrap(), ["report.txt", "old report.txt"]);

        let file = folder.disk().join("report.txt");
        let there = |path: &Path| engine.search.still_there(path.into()).unwrap().next_blocking().unwrap();
        assert!(there(&file));
        fs::remove_file(&file).unwrap();
        assert!(!there(&file));
        wait_until(|| names().len() == 2);
        drop(index);
        engine.search.close();
        assert!(!engine.search.has_index());
        assert!(fs::read_dir(folder.0.join("data/index")).unwrap().count() > 0, "the names were saved");
    }

    /// Making a link needs special rights, so this looks at one that every Windows has.
    #[test]
    fn a_folder_behind_a_link_is_noticed() {
        let shared = PathBuf::from(std::env::var_os("ProgramData").unwrap());
        assert!(!shared.ancestors().any(is_link));
        assert!(shared.join("Application Data").join("inner").ancestors().any(is_link));
    }

    #[test]
    fn the_index_is_on_unless_the_setting_says_no() {
        let (_folder, engine) = TestFolder::new("setting");
        assert!(wants_index(&engine.settings));
        engine.settings.change(|settings| drop(settings.other.insert("index".into(), false.into()))).unwrap();
        assert!(!wants_index(&engine.settings));
        engine.search.start(&engine.settings);
        assert!(!engine.search.has_index());
    }

    #[test]
    fn a_removed_app_leaves_the_list() {
        let (_folder, engine) = TestFolder::new("apps");
        let gone = App { name: "Gone".into(), launch_id: "Gone.For.Test".into() };
        *engine.search.0.apps.lock().unwrap() = [gone.clone()].into();
        let apps = engine.search.load_apps().unwrap().next_blocking().unwrap().unwrap();
        assert!(!apps.is_empty() && !apps.contains(&gone));
        assert!(apps.is_sorted_by_key(|app| app.name.to_lowercase()));
        assert_eq!(engine.search.apps().len(), apps.len());
    }
}
