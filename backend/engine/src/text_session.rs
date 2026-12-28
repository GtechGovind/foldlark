//! The index of text from turning it on to turning it off: follows the chosen folders, and asks the plugin to
//! read what changed.
//!
//! Its thread sleeps until something happens. While nothing changes, neither the app nor the plugin does anything.

use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use backend_core::{
    locks::lock,
    search::{Build, BuildDone, BuildPart, TextAsk, Touched, WaitsFor, is_within},
};
use backend_index::{Change, Heard, watch};
use backend_system::{power::is_on_battery, signal::Signal};
use plugin_api::{Plugin, PluginError};

use crate::{index::join, text_index::TextIndexState};

/// The window was just drawn, and other things are more urgent.
const QUIET: Duration = Duration::from_secs(10);
/// Someone who saves a file often saves it again soon.
const REST: Duration = Duration::from_secs(5);
/// Between two rounds, so that a program that writes all the time does not keep the disk busy.
const BETWEEN: Duration = Duration::from_secs(60);
/// The plugin says twice in a second that it goes on. Listing a large folder may take a while.
const SILENCE: Duration = Duration::from_secs(120);
/// With more changes than this, comparing everything is less work.
const MANY: usize = 5000;
/// After so many failures in a row, only turning it off and on again tries once more.
const FAILURES: u32 = 3;

pub struct TextSession {
    pub folders: Vec<PathBuf>,
    /// The app's own folder. Its files change whenever anything is done here, so following them would never end.
    data: Arc<Path>,
    stop: Signal,
    now: Mutex<Now>,
    /// Wakes the thread.
    news: Sender<()>,
    heard: Mutex<Option<Receiver<()>>>,
}

struct Now {
    state: TextIndexState,
    files: u64,
    /// Everything must be compared, because it never was or something was missed.
    all: bool,
    /// The plugin compares everything just now.
    comparing: bool,
    /// What changed, and whether it came, went or has a new name.
    changed: HashMap<PathBuf, bool>,
    /// What the plugin reads just now.
    reading: HashMap<PathBuf, bool>,
    /// Folders whose changes are heard. One that was away has none, and is searched directly.
    followed: Vec<PathBuf>,
}

impl TextSession {
    pub fn new(folders: Vec<PathBuf>, data: Arc<Path>) -> io::Result<Self> {
        let (news, heard) = channel();
        let now = Now {
            state: TextIndexState::Starting,
            files: 0,
            all: true,
            comparing: false,
            changed: HashMap::new(),
            reading: HashMap::new(),
            followed: Vec::new(),
        };
        let (stop, now, heard) = (Signal::new()?, Mutex::new(now), Mutex::new(Some(heard)));
        Ok(Self { folders, data, stop, now, news, heard })
    }

    pub fn state(&self) -> (TextIndexState, u64) {
        let now = lock(&self.now);
        (now.state, now.files)
    }

    /// The folders that are completely in the index, and what changed in them since.
    pub fn known(&self) -> (Vec<PathBuf>, Vec<Touched>) {
        let now = lock(&self.now);
        if now.all || now.comparing || now.state == TextIndexState::Unavailable {
            return Default::default();
        }
        let changed = now.changed.iter().chain(&now.reading).map(touched).collect();
        (now.followed.clone(), changed)
    }

    /// Lets [`Self::run`] end soon.
    pub fn end(&self) {
        self.stop.set();
        self.wake();
    }

    /// Works until [`Self::end`]. `measure` is called when the size on the disk may be new.
    pub fn run(self: &Arc<Self>, plugin: &Plugin, measure: &dyn Fn()) {
        measure();
        let Some(heard) = lock(&self.heard).take() else { return };
        if self.stop.wait(QUIET) {
            return;
        }
        // Before anything is read, so no change is missed in between.
        let followers = self.follow(&heard);
        let mut failures = 0;
        while failures < FAILURES && !self.stop.is_set() {
            let pause = match self.read(plugin) {
                Ok(None) => {
                    failures = 0;
                    BETWEEN
                }
                Ok(Some(reason)) => {
                    lock(&self.now).state = TextIndexState::Waiting(reason);
                    BETWEEN
                }
                Err(PluginError::Stopped) => break,
                Err(PluginError::Missing | PluginError::OtherVersion | PluginError::GaveUp) => {
                    failures = FAILURES;
                    continue;
                }
                Err(_) => {
                    failures += 1;
                    BETWEEN
                }
            };
            measure();
            self.sleep(&heard, pause);
        }
        if failures == FAILURES {
            lock(&self.now).state = TextIndexState::Unavailable;
            self.stop.set();
        }
        followers.into_iter().for_each(|thread| join(Some(thread)));
    }

    /// Hears about changes in every folder that is there. Returns when all of them have begun.
    fn follow(self: &Arc<Self>, heard: &Receiver<()>) -> Vec<thread::JoinHandle<()>> {
        let mut followers = Vec::new();
        for folder in self.folders.clone() {
            let session = self.clone();
            let run = move || {
                // An error means that it is not there. It is then searched directly, until the next start.
                let _ = watch(&folder, &session.stop, |heard| session.hear(&folder, heard));
                lock(&session.now).followed.retain(|other| *other != folder);
                session.wake();
            };
            // Without a thread it is searched directly too.
            followers.extend(thread::Builder::new().name("text-changes".into()).spawn(run));
        }
        // Each one wakes us when it has begun or failed.
        for _ in &followers {
            let _ = heard.recv();
        }
        followers
    }

    fn hear(&self, folder: &Path, heard: Heard) -> bool {
        let mut now = lock(&self.now);
        match heard {
            Heard::Ready => {
                now.followed.push(folder.into());
                // What happened before this moment was not heard.
                now.all = true;
            }
            Heard::Overflow => now.all = true,
            Heard::Changes(changes) => {
                for change in changes {
                    let (path, moved) = match change {
                        Change::Written(path) => (path, false),
                        Change::Added(path)
                        | Change::RenamedFrom(path)
                        | Change::RenamedTo(path)
                        | Change::Touched(path) => (path, true),
                    };
                    let path = folder.join(path);
                    if path.to_str().is_some() && !is_within(&path, &self.data) {
                        *now.changed.entry(path).or_default() |= moved;
                    }
                }
                if now.changed.is_empty() {
                    return true;
                }
            }
        }
        if now.changed.len() > MANY {
            now.all = true;
        }
        if now.all {
            now.changed.clear();
        }
        drop(now);
        self.wake();
        true
    }

    /// Asks the plugin to bring the index in line with the disk. `Some` when it must go on later.
    fn read(&self, plugin: &Plugin) -> Result<Option<WaitsFor>, PluginError> {
        if is_on_battery() {
            return Ok(Some(WaitsFor::Power));
        }
        let changed = {
            let mut now = lock(&self.now);
            now.state = TextIndexState::Reading;
            now.reading = std::mem::take(&mut now.changed);
            now.comparing = std::mem::take(&mut now.all);
            (!now.comparing).then(|| now.reading.iter().map(touched).collect())
        };
        let ask = TextAsk::Build(Build { folders: self.folders.clone(), changed });
        let mut on_part = |part: BuildPart| lock(&self.now).files = part.files;
        let result: Result<BuildDone, _> = plugin.call(&ask, SILENCE, &|| self.stop.is_set(), &mut on_part);
        let mut now = lock(&self.now);
        let read = std::mem::take(&mut now.reading);
        let was_comparing = std::mem::take(&mut now.comparing);
        if matches!(&result, Ok(done) if done.waits_for.is_none()) {
            now.state = TextIndexState::Ready;
        } else {
            now.all |= was_comparing;
            for (path, moved) in read {
                *now.changed.entry(path).or_default() |= moved;
            }
        }
        let done = result?;
        now.files = done.files;
        Ok(done.waits_for)
    }

    /// Sleeps until there is something to read, and then as long as `pause` still lasts.
    fn sleep(&self, heard: &Receiver<()>, pause: Duration) {
        let until = Instant::now() + pause;
        while !self.has_work() && !self.stop.is_set() {
            let _ = heard.recv();
        }
        let until = until.max(Instant::now() + REST);
        while !self.stop.is_set() {
            let left = until.saturating_duration_since(Instant::now());
            // What is heard now is read together with the rest.
            if left.is_zero() || heard.recv_timeout(left) == Err(RecvTimeoutError::Disconnected) {
                return;
            }
        }
    }

    fn has_work(&self) -> bool {
        let now = lock(&self.now);
        now.all || !now.changed.is_empty()
    }

    fn wake(&self) {
        // Nobody listens any more after the end.
        let _ = self.news.send(());
    }
}

fn touched((path, moved): (&PathBuf, &bool)) -> Touched {
    Touched { path: path.clone(), moved: *moved }
}
