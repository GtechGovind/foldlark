//! Add-ons that other people wrote. Each runs shut in, in a program of its own, and only answers questions.
//!
//! Nothing it answers is believed before it is checked. What the user agreed to is in the settings, and an add-on
//! never gets more, whatever is in its folder. `installing.rs` puts them there and takes them away.

mod given;
mod installing;
mod shown;

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io,
    os::windows::io::{AsHandle, BorrowedHandle},
    path::{Path, PathBuf},
    process,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use backend_core::{
    logs::{Job, events},
    operations::received::received_name,
    settings::{Manifest, Settings, Trouble, Want},
};
use backend_system::operations::OperationError;
use plugin_api::{
    Lock, Plugin, PluginError,
    extensions::{Item, MOST_FILES, Made, Question, WIDEST},
};
use serde::{Deserialize, de::DeserializeOwned};

use crate::{
    Cancel, Running, Shared,
    archives::Archives,
    media::{Preview, preview_text},
    settings::SettingsStore,
};

use given::Given;
pub use installing::Offer;
use shown::{Checked, LONGEST_TOLD, checked, clean};

/// Enough to work on large files, and little enough that the PC does not notice.
const MEMORY: usize = 256 << 20;
/// For one screen of rows. A column that takes longer shows nothing.
const COLUMN_LIMIT: Duration = Duration::from_millis(200);
const VIEW_LIMIT: Duration = Duration::from_secs(5);
const ACTION_LIMIT: Duration = Duration::from_secs(60);
/// Failures in a row before an add-on is switched off.
const MOST_STRIKES: u32 = 3;
/// Letters of a cell of a column.
const LONGEST_CELL: usize = 100;

/// It was switched off just now, because it failed too often. The settings say why.
pub const STOPPED: &str = "addon_stopped";

#[derive(Clone)]
pub struct Extensions(pub(crate) Arc<Parts>);

pub(crate) struct Parts {
    /// `<data>\addons`, with a folder for each add-on and one for unfinished work.
    pub(crate) folder: PathBuf,
    pub(crate) archives: Archives,
    pub(crate) settings: SettingsStore,
    running: Mutex<HashMap<String, Arc<Program>>>,
    is_clean: Mutex<bool>,
    /// Those that were just switched off, until the window has told the user.
    stopped: (async_channel::Sender<Stopped>, async_channel::Receiver<Stopped>),
}

/// An add-on that the app switched off, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stopped {
    pub name: String,
    pub trouble: Trouble,
}

struct Program {
    version: String,
    plugin: Plugin,
    strikes: Mutex<Strikes>,
}

#[derive(Default)]
struct Strikes {
    count: u32,
    last: Option<Instant>,
}

/// What an action did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub tell: Option<String>,
    /// New files in a folder of our own. The user decides whether they are copied to where the items are.
    pub files: Vec<PathBuf>,
}

/// What a column shows, with nothing for a file it is not for.
pub type Cells = Vec<Option<String>>;

/// An add-on sends one answer and no parts, so that it cannot go on for ever.
#[derive(Deserialize)]
enum NoPart {}

impl Extensions {
    pub(crate) fn new(shared: &Shared, archives: &Archives, settings: &SettingsStore) -> Self {
        Self(Arc::new(Parts {
            folder: shared.data.join("addons"),
            archives: archives.clone(),
            settings: settings.clone(),
            running: Mutex::default(),
            is_clean: Mutex::default(),
            stopped: async_channel::unbounded(),
        }))
    }

    /// The next add-on that is switched off, whatever it was asked. Each is told once.
    pub async fn next_stopped(&self) -> Option<Stopped> {
        self.0.stopped.1.recv().await.ok()
    }

    /// Does what the user chose in the menu. Sends one result, where an error is a short fixed reason.
    pub fn run(
        &self,
        id: String,
        action: String,
        items: Vec<PathBuf>,
    ) -> io::Result<Running<Result<Outcome, &'static str>>> {
        let this = self.clone();
        Running::start("add-on action", move |events, cancel| {
            events.send(this.act(&id, action, &items, cancel));
        })
    }

    fn act(&self, id: &str, action: String, items: &[PathBuf], cancel: &Cancel) -> Result<Outcome, &'static str> {
        let manifest = self.manifest(id)?;
        let takes_folders = manifest.actions.iter().any(|own| own.id == action && own.folders);
        let given = items.iter().map(|path| Given::new(&manifest, path)).collect::<Result<Vec<_>, _>>()?;
        // The menu does not know of several items which ones are folders.
        if !takes_folders && given.iter().any(|given| given.item.is_folder) {
            return Err("addon_no_folders");
        }
        let may_write = manifest.wants(Want::Write);
        let check = |made: Made| {
            let is_fine = made.files.len() <= MOST_FILES && (may_write || made.files.is_empty());
            let files = is_fine.then_some(made.files)?.into_iter();
            // All of them, before anything is written.
            let files: Option<Vec<_>> = files.map(|file| Some((file.name, file.content.bytes()?))).collect();
            Some((made.tell, files?))
        };
        let ask = |items| Question::Action { id: action.clone(), items };
        let (tell, files) = self.ask(&manifest, &ask, given, ACTION_LIMIT, cancel, check)?;
        let tell = tell.map(|text| clean(&text, LONGEST_TOLD, true)).filter(|text| !text.is_empty());
        Ok(Outcome { tell, files: self.keep(files)? })
    }

    /// Writes new files into a folder of our own.
    fn keep(&self, files: Vec<(String, Vec<u8>)>) -> Result<Vec<PathBuf>, &'static str> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        let folder = self.work_folder()?;
        let write = |(name, bytes): (String, Vec<u8>)| {
            let path = folder.join(received_name(&name));
            // Two with one name are a mistake of the add-on, and neither may get lost.
            let mut file = OpenOptions::new().write(true).create_new(true).open(&path)?;
            io::Write::write_all(&mut file, &bytes)?;
            // The mark of a file from the internet: Windows warns before it runs. Some drives keep no marks.
            let mut mark = path.clone().into_os_string();
            mark.push(":Zone.Identifier");
            let _ = fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n");
            Ok(path)
        };
        files.into_iter().map(write).collect::<io::Result<_>>().map_err(|error| {
            let _ = fs::remove_dir_all(&folder);
            code(error)
        })
    }

    /// What a column shows for each of these files, in the same order. Files that are only in the cloud are not
    /// asked about when the add-on would read them.
    pub fn column(
        &self,
        id: String,
        column: String,
        files: Vec<PathBuf>,
    ) -> io::Result<Running<Result<Cells, &'static str>>> {
        let this = self.clone();
        Running::start("add-on column", move |events, cancel| {
            events.send(this.cells(&id, &column, &files, cancel));
        })
    }

    fn cells(&self, id: &str, column: &str, files: &[PathBuf], cancel: &Cancel) -> Result<Cells, &'static str> {
        let manifest = self.manifest(id)?;
        let mut cells = vec![None; files.len()];
        let mut places = Vec::new();
        let mut given = Vec::new();
        for (at, file) in files.iter().enumerate() {
            if cancel.is_stopped() {
                return Err("cancelled");
            }
            // A file that is gone or closed to us has an empty cell.
            if let Ok(one) = Given::new(&manifest, file) {
                places.push(at);
                given.push(one);
            }
        }
        if given.is_empty() {
            return Ok(cells);
        }
        let check = |found: Cells| (found.len() == places.len()).then_some(found);
        let ask = |items| Question::Column { id: column.into(), items };
        let found = self.ask(&manifest, &ask, given, COLUMN_LIMIT, cancel, check)?;
        for (at, text) in places.into_iter().zip(found) {
            cells[at] = text.map(|text| clean(&text, LONGEST_CELL, false)).filter(|text| !text.is_empty());
        }
        Ok(cells)
    }

    /// The preview of a file by the first add-on that is for it. `None` when there is none or it failed, so that
    /// the app shows what it can itself.
    pub(crate) fn view(&self, path: &Path, edge: u32, columns: usize, cancel: &Cancel) -> Option<Preview> {
        let name = path.file_name()?.to_string_lossy();
        let (id, viewer) = self.0.settings.read(|settings| {
            settings.extensions_on().find_map(|manifest| {
                let viewer = manifest.viewers.iter().find(|viewer| viewer.is_for(&name))?;
                Some((manifest.id.clone(), viewer.id.clone()))
            })
        })?;
        let manifest = self.manifest(&id).ok()?;
        let given = Given::new(&manifest, path).ok()?;
        let edge = edge.min(WIDEST);
        let ask = |mut items: Vec<Item>| Question::View {
            id: viewer.clone(),
            item: items.pop().unwrap_or_default(),
            width: edge,
            height: edge,
        };
        let shown = self.ask(&manifest, &ask, vec![given], VIEW_LIMIT, cancel, checked).ok()?;
        Some(match shown {
            Checked::Table(table) => Preview::Table(table),
            Checked::Picture(picture) => Preview::Sharp(picture),
            Checked::Text(text) => {
                let file = self.work_folder().ok()?.join("text.txt");
                fs::write(&file, text).ok()?;
                preview_text(&file, columns, cancel).ok()?
            }
        })
    }

    /// The add-on as the user agreed to it, when it is on.
    fn manifest(&self, id: &str) -> Result<Manifest, &'static str> {
        let find = |settings: &Settings| settings.extensions_on().find(|manifest| manifest.id == id).cloned();
        self.0.settings.read(find).ok_or("addon_off")
    }

    /// Asks one question. What `check` refuses counts as rubbish.
    fn ask<A: DeserializeOwned, T>(
        &self,
        manifest: &Manifest,
        question: &dyn Fn(Vec<Item>) -> Question,
        given: Vec<Given>,
        limit: Duration,
        cancel: &Cancel,
        check: impl FnOnce(A) -> Option<T>,
    ) -> Result<T, &'static str> {
        let job = Job::start(events::EXTENSION_RUN);
        let begun = Instant::now();
        let program = self.program(manifest);
        let files: Vec<BorrowedHandle> =
            given.iter().filter_map(|given| given.file.as_ref()).map(AsHandle::as_handle).collect();
        let question = |numbers: &[u64]| {
            let mut numbers = numbers.iter();
            let number = |given: &Given| {
                let file = given.file.as_ref().and_then(|_| numbers.next().copied());
                Item { file, ..given.item.clone() }
            };
            question(given.iter().map(number).collect())
        };
        let answer = program
            .plugin
            .call_with(&files, &question, limit, &|| cancel.is_stopped(), &mut |part: NoPart| match part {})
            .and_then(|answer| check(answer).ok_or(PluginError::Broken));
        let (error, trouble) = match answer {
            Ok(answer) => {
                *lock(&program.strikes) = Strikes::default();
                job.done(None);
                return Ok(answer);
            }
            // The log says by itself that it was cancelled.
            Err(PluginError::Stopped) => return Err("cancelled"),
            Err(PluginError::TooSlow) => ("addon_slow", Some(Trouble::Slow)),
            Err(PluginError::Broken | PluginError::GaveUp) => ("addon_broken", Some(Trouble::Crashed)),
            Err(PluginError::Failed(code)) if code == "too_much_memory" => ("addon_broken", Some(Trouble::Crashed)),
            // It says itself that it cannot do this. Its words are not ours to show.
            Err(PluginError::Failed(_)) => ("addon_failed", None),
            Err(PluginError::OtherVersion) => ("addon_too_new", None),
            Err(PluginError::Missing) => ("addon_missing", None),
        };
        job.failed(error);
        let is_last = trouble.is_some_and(|trouble| self.strike(manifest, &program, begun, trouble));
        Err(if is_last { STOPPED } else { error })
    }

    /// Counts a failure. True when it was one too many, and the add-on is off now.
    fn strike(&self, manifest: &Manifest, program: &Arc<Program>, begun: Instant, trouble: Trouble) -> bool {
        {
            let mut strikes = lock(&program.strikes);
            // The program ended under several questions at once. That is one failure.
            if strikes.last.is_some_and(|last| last > begun) {
                return false;
            }
            (strikes.count, strikes.last) = (strikes.count + 1, Some(Instant::now()));
            if strikes.count < MOST_STRIKES {
                return false;
            }
        }
        self.stop(&manifest.id);
        // When it cannot be saved, it counts until the app closes.
        let _ = self.0.settings.change(|settings| settings.stop_extension(&manifest.id, trouble));
        // Never full, and never closed while we have both ends.
        let _ = self.0.stopped.0.try_send(Stopped { name: manifest.name.clone(), trouble });
        true
    }

    fn program(&self, manifest: &Manifest) -> Arc<Program> {
        let mut running = lock(&self.0.running);
        if let Some(program) = running.get(&manifest.id).filter(|program| program.version == manifest.version) {
            return program.clone();
        }
        let path = self.folder_of(manifest).join(&manifest.program);
        let lock = Lock { name: format!("Foldlark.AddOn.{}", manifest.id), memory: MEMORY, draws: false };
        let plugin = Plugin::at(path, Vec::new()).locked(lock);
        let program = Arc::new(Program { version: manifest.version.clone(), plugin, strikes: Mutex::default() });
        running.insert(manifest.id.clone(), program.clone());
        program
    }

    /// Ends its program, as soon as nobody waits for an answer of it.
    pub(crate) fn stop(&self, id: &str) {
        lock(&self.0.running).remove(id);
    }

    pub(crate) fn folder_of(&self, manifest: &Manifest) -> PathBuf {
        self.0.folder.join(&manifest.id).join(&manifest.version)
    }

    /// Where unfinished and short-lived things are. No add-on has this name, because theirs have a dot.
    pub(crate) fn work(&self) -> PathBuf {
        self.0.folder.join("work")
    }

    /// A new empty folder of our own. Removed a day later.
    pub(crate) fn work_folder(&self) -> Result<PathBuf, &'static str> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        const KEEP: Duration = Duration::from_secs(24 * 60 * 60);
        let all = self.work();
        if !std::mem::replace(&mut *lock(&self.0.is_clean), true) {
            for old in fs::read_dir(&all).into_iter().flatten().flatten() {
                let age = old.metadata().and_then(|data| data.modified()).ok().and_then(|made| made.elapsed().ok());
                if age.is_some_and(|age| age > KEEP) {
                    // One that is in use stays until the next time.
                    let _ = fs::remove_dir_all(old.path());
                }
            }
        }
        let started = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
        let folder = all.join(format!("{started:x}-{}-{}", process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&folder).map_err(code)?;
        Ok(folder)
    }
}

pub(crate) fn code(error: io::Error) -> &'static str {
    OperationError::from(error).code()
}

/// A panic elsewhere does not make what is kept here wrong.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
