//! Sorts files as they arrive.
//!
//! One thread for each folder hears what changes there. This one waits until a file is complete, and then moves it.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, OpenOptions},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::mpsc::{RecvTimeoutError, Sender, channel},
    thread,
    time::{Duration, Instant, SystemTime},
};

use backend_core::{
    items::{Item, ItemKind},
    operations::conflicts::Answer,
    organise::rules::is_unfinished,
};
use backend_system::folders::{Change, FolderWatch, Update};

use super::{FolderRules, RulesNews, trial};
use crate::{
    Cancel, Events,
    operations::{Event, Operations, Reply, Task},
};

/// A file must stay as it is for this long before it counts as complete.
const REST: Duration = Duration::from_secs(2);
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// Many programs save by putting a new file in the place of the old one. That is no arrival.
const SAVING: Duration = Duration::from_secs(10);
/// A folder that is not there, such as one on a USB drive, is looked for again after this.
const RETRY: Duration = Duration::from_secs(30);
/// Others may read and delete it, but nobody writes to it.
const NO_WRITERS: u32 = 1 | 4;

enum Message {
    /// The folder is followed from now on, and has these names.
    Opened(usize, Vec<String>),
    Update(usize, Update),
}

/// The size and date of a file.
type Look = (u64, Option<SystemTime>);

struct Folder {
    path: PathBuf,
    /// Files that stay. With a time when they just went away.
    known: HashMap<String, Option<Instant>>,
    /// New files, how they looked last, and since when.
    waiting: HashMap<String, (Look, Instant)>,
    /// Files that another program still writes, by their name. They get another name when they are complete.
    unfinished: HashSet<String>,
    /// Files that were moved. One that comes back the same was brought back on purpose, or goes in circles.
    sent: HashMap<String, Look>,
}

pub fn follow(operations: &Operations, all: &[FolderRules], events: &Events<RulesNews>, cancel: &Cancel) {
    let (sender, messages) = channel();
    let mut folders = Vec::new();
    for set in all.iter().filter(|set| set.as_they_arrive && !set.rules.is_empty()) {
        if watch(folders.len(), set.folder.clone(), sender.clone(), cancel) {
            folders.push(Folder::new(set.folder.clone()));
        }
    }
    // Now the messages end when the threads do.
    drop(sender);
    while !cancel.is_stopped() {
        let is_waiting = folders.iter().any(|folder| !folder.waiting.is_empty());
        let message = if is_waiting {
            messages.recv_timeout(LOOK_EVERY)
        } else {
            messages.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match message {
            Ok(Message::Opened(at, names)) => folders[at].open(names),
            Ok(Message::Update(at, update)) => folders[at].hear(update),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        for folder in &mut folders {
            folder.sort(operations, all, events);
        }
    }
}

/// Follows one folder on a thread of its own, also when it goes and comes back.
fn watch(at: usize, folder: PathBuf, sender: Sender<Message>, cancel: &Cancel) -> bool {
    let Ok(stop) = cancel.signal() else { return false };
    let work = move || {
        while !stop.is_set() {
            if folder.is_dir()
                && let Ok(watch) = FolderWatch::open(&folder)
            {
                // After opening, so that nothing is missed in between.
                let _ = sender.send(Message::Opened(at, names(&folder)));
                let _ =
                    watch.run(&stop, &|| Duration::ZERO, &mut |update| _ = sender.send(Message::Update(at, update)));
            }
            stop.wait(RETRY);
        }
    };
    thread::Builder::new().name("rules watch".into()).spawn(work).is_ok()
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect()
}

impl Folder {
    fn new(path: PathBuf) -> Self {
        Self { path, known: HashMap::new(), waiting: HashMap::new(), unfinished: HashSet::new(), sent: HashMap::new() }
    }

    fn open(&mut self, names: Vec<String>) {
        self.waiting.clear();
        let (unfinished, known): (Vec<_>, Vec<_>) = names.into_iter().partition(|name| is_unfinished(name));
        self.unfinished = unfinished.into_iter().collect();
        self.known = known.into_iter().map(|name| (name, None)).collect();
    }

    fn hear(&mut self, update: Update) {
        let changes = match update {
            Update::Changes(changes) => changes,
            // Only the folder itself has rules.
            Update::Below(_) => return,
            Update::ListAgain => {
                let names = names(&self.path);
                let there: HashSet<&String> = names.iter().collect();
                self.known.retain(|name, _| there.contains(name));
                self.waiting.retain(|name, _| there.contains(name));
                return names.into_iter().for_each(|name| self.arrived(name));
            }
        };
        for change in changes {
            match change {
                Change::Added(item) | Change::Replaced(item) => self.arrived(item.name),
                Change::Renamed { from, to } => {
                    // Browsers rename a file once it is complete. An old file with a new name is still an old file.
                    let is_old = self.known.contains_key(&from);
                    self.left(&from);
                    if is_old {
                        self.waiting.remove(&to.name);
                        self.known.insert(to.name, None);
                    } else {
                        self.arrived(to.name);
                    }
                }
                Change::Removed(name) => self.left(&name),
                // How a waiting file looks is read again anyway.
                Change::Changed(_) => {}
            }
        }
    }

    fn arrived(&mut self, name: String) {
        match self.known.get(&name) {
            Some(None) => {}
            Some(Some(left)) if left.elapsed() < SAVING => _ = self.known.insert(name, None),
            _ if is_unfinished(&name) => _ = self.unfinished.insert(name),
            _ => {
                self.known.remove(&name);
                self.waiting.entry(name).or_insert(((0, None), Instant::now()));
            }
        }
    }

    fn left(&mut self, name: &str) {
        self.waiting.remove(name);
        self.unfinished.remove(name);
        if let Some(left) = self.known.get_mut(name) {
            *left = Some(Instant::now());
        }
        self.known.retain(|_, left| left.is_none_or(|left| left.elapsed() < SAVING));
    }

    /// Moves the files that are complete by now.
    fn sort(&mut self, operations: &Operations, all: &[FolderRules], events: &Events<RulesNews>) {
        let mut ready = Vec::new();
        self.waiting.retain(|name, (look, since)| {
            let Some(item) = item(&self.path, name) else { return false };
            let now = (item.size, item.modified);
            if now != *look {
                (*look, *since) = (now, Instant::now());
            } else if since.elapsed() >= REST {
                *since = Instant::now();
                // Some browsers keep the last name for an empty file while the real one grows beside it.
                let is_kept_free = item.size == 0 && self.unfinished.contains(&format!("{name}.part"));
                if !is_kept_free && !is_written(&self.path.join(name)) {
                    ready.push(item);
                }
            }
            true
        });
        if ready.is_empty() {
            return;
        }
        let back: HashSet<String> = ready
            .iter()
            .filter(|file| self.sent.get(&file.name) == Some(&(file.size, file.modified)))
            .map(|file| file.name.clone())
            .collect();
        ready.retain(|file| {
            let is_back = back.contains(&file.name);
            if is_back {
                self.stays(&file.name);
            }
            !is_back
        });
        let trial = trial(&self.path, &ready, all);
        for code in trial.lines.iter().filter_map(|line| line.to.as_ref().err()) {
            events.send(RulesNews::Stays(code));
        }
        let moves = trial.moves();
        let failed = if moves.is_empty() { HashMap::new() } else { run(operations, moves.clone()) };
        let moving: HashSet<&PathBuf> = moves.iter().map(|(from, _)| from).collect();
        for file in ready {
            let path = self.path.join(&file.name);
            match failed.get(&path) {
                None if moving.contains(&path) => {
                    self.waiting.remove(&file.name);
                    self.sent.insert(file.name, (file.size, file.modified));
                }
                // The next look tries again.
                Some(&"in_use") => {}
                _ => self.stays(&file.name),
            }
        }
        let done = moves.len() - failed.len();
        if done > 0 {
            events.send(RulesNews::Sorted(done));
        }
        if let Some(code) = failed.values().find(|code| **code != "in_use") {
            events.send(RulesNews::Stays(code));
        }
    }

    fn stays(&mut self, name: &str) {
        self.waiting.remove(name);
        self.known.insert(name.to_owned(), None);
    }
}

/// Moves the files, also when nobody listens any more: half a move helps nobody. Returns those that failed.
fn run(operations: &Operations, moves: Vec<(PathBuf, PathBuf)>) -> HashMap<PathBuf, &'static str> {
    let every = |code| moves.iter().map(|(from, _)| (from.clone(), code)).collect();
    let Ok(job) = operations.start(Task::Sort(moves.clone())) else { return every("failed") };
    let mut failed = HashMap::new();
    while let Some(event) = job.next_blocking() {
        match event {
            // Only when another program took the name in this moment.
            Event::Ask(_) => job.reply(Reply::Conflict { answer: Answer::KeepBoth, same_for_the_rest: true }),
            Event::Failed(failures) => failed.extend(failures.into_iter().map(|failure| (failure.path, failure.code))),
            Event::Finished(summary) => {
                if let Some(code) = summary.problem {
                    return every(code);
                }
            }
            Event::Waiting | Event::Progress(_) => {}
        }
    }
    failed
}

/// `None` when it is gone, or a folder.
fn item(folder: &Path, name: &str) -> Option<Item> {
    const HIDDEN: u32 = 2;
    const SYSTEM: u32 = 4;
    let data = fs::symlink_metadata(folder.join(name)).ok().filter(|data| !data.is_dir())?;
    Some(Item {
        name: name.to_owned(),
        kind: ItemKind::File,
        size: data.len(),
        modified: data.modified().ok(),
        hidden: data.file_attributes() & HIDDEN != 0,
        system: data.file_attributes() & SYSTEM != 0,
        cloud_only: crate::operations::is_cloud_only(&data),
    })
}

/// Whether another program may still write to it. In doubt it is.
fn is_written(path: &Path) -> bool {
    OpenOptions::new().read(true).share_mode(NO_WRITERS).open(path).is_err()
}
