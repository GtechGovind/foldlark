//! Keeps one drive right: load the saved names, scan, then follow every change.
//! Loading, catching up and the last save run at normal speed. Everything else is background work.
//! This thread is the only one that changes the drive's names.

use std::{
    cell::Cell,
    fs, mem,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc::{Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

use backend_core::logs::{Job, events};

use crate::{
    background::{self, Workers},
    drive::journal::{self, Position},
    drive::list::ListError,
    drive::refresh::{Refresh, Seen},
    drive::watch::{Change, Heard, watch},
    drive::{Drive, Message},
    lock,
    names::search::now,
    names::snapshot::{self, Known},
    names::{Names, ROOT},
    read, write,
};

/// Changes are collected this long before they are applied together. The promise is 2 seconds.
const COLLECT: Duration = Duration::from_millis(500);
/// The same while nobody searches. Programs write to the same few files all the time, and that is one look then.
const COLLECT_UNSEEN: Duration = Duration::from_secs(10);
/// When programs change very many files, following them unseen takes one part in this many of the time...
const SHARE: u32 = 20;
/// ...but nothing waits longer than this, or too much would pile up.
const COLLECT_MOST: Duration = Duration::from_secs(60);
/// After a flood of changes the whole drive is read again, but that takes at most one part in this many of the time.
const REST: u32 = 10;
/// How old the saved copy may get while the index runs. The next start corrects it anyway.
const SAVE_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Windows' list of changes misses what another system wrote to the drive, so the whole drive is read now and then.
const READ_ALL_AFTER: u32 = 7 * 24 * 60 * 60;
/// A change is surely heard after this time.
const HEARD_AFTER: Duration = Duration::from_secs(5);
/// Erased entries that are worth packing the lists for.
const MANY_REMOVED: usize = 50_000;

/// Runs until the drive is removed or its thread is told to stop.
pub fn follow(drive: &Drive, folder: &Path, workers: &Workers, messages: &Receiver<Message>) {
    let file = folder.join(snapshot::file_name(&drive.root));
    if !drive.root.is_dir() {
        // It may have gone without a word after its last thread ended.
        drive.online.store(false, Ordering::Release);
        return;
    }
    let (mut saved, known) = load(drive, &file).unzip();
    let known = Cell::new(known.flatten());
    drive.online.store(true, Ordering::Release);
    thread::scope(|scope| {
        // Watching stays at normal speed, or Windows' list of changes could run over.
        let watcher = thread::Builder::new().name("index-watch".into());
        let watching = watcher.spawn_scoped(scope, || {
            // Without a watcher, the drive can still be searched. It is right again after the next scan.
            let _ = watch(&drive.root, &drive.stop, |heard| drive.hear(heard));
            drive.send(Message::WatchEnded);
        });
        if watching.is_err() {
            drive.send(Message::WatchEnded);
        }
        background::begin();
        let worker = Worker {
            drive,
            workers,
            known: &known,
            heard: Cell::default(),
            looked: Cell::new((Instant::now(), Duration::ZERO)),
            applying: Cell::default(),
            is_following: Cell::new(false),
            seen: Mutex::default(),
        };
        // Says whether watching began. An early search must not cut this short, or changes until then are missed.
        // Later changes wait until the scan is done, and an earlier hint from outside is answered by the scan itself.
        let is_early = |message: &Message| matches!(message, Message::Wanted | Message::Heard(Heard::Changes(_)));
        let first = messages.iter().find(|message| !is_early(message));
        if !matches!(first, Some(Message::Stop) | None) && worker.look_everywhere().is_ok() {
            // An older copy is good enough for the next start, which corrects it.
            if saved.is_none() {
                save(drive, known.get(), &file, &mut saved);
            }
            if !matches!(first, Some(Message::WatchEnded)) {
                worker.follow_changes(messages, &mut || save(drive, known.get(), &file, &mut saved));
            }
            // Someone may wait for this one: the app closes, or the drive is ejected.
            background::end();
            save(drive, known.get(), &file, &mut saved);
        }
        drive.stop.set();
    });
    if !drive.root.is_dir() {
        drive.online.store(false, Ordering::Release);
        if saved.is_some() {
            *write(&drive.names) = Names::new();
        }
    }
    drive.news.tell();
}

/// Uses the saved names when there are none yet. Returns the state that is on the disk, and up to where it is right.
fn load(drive: &Drive, file: &Path) -> Option<(u64, Option<Known>)> {
    if read(&drive.names).count() > 0 || !file.exists() {
        return None;
    }
    let job = Job::start(events::INDEX_LOAD);
    match snapshot::load(file) {
        Ok((names, known)) => {
            let (count, changes) = (names.count(), names.changes);
            if let Ok(data) = fs::metadata(file) {
                drive.saved.store(data.len(), Ordering::Relaxed);
                let since = data.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok());
                drive.updated.store(since.map_or(0, |since| since.as_secs() as u32), Ordering::Relaxed);
            }
            *write(&drive.names) = names;
            drive.online.store(true, Ordering::Release);
            drive.news.tell();
            job.done(Some(count as u64));
            Some((changes, known))
        }
        Err(error) => {
            // The scan that follows builds everything again and replaces the file.
            job.failed(error.code());
            None
        }
    }
}

fn save(drive: &Drive, known: Option<Known>, file: &Path, saved: &mut Option<u64>) {
    let names = read(&drive.names);
    if *saved != Some(names.changes)
        && let Ok(size) = snapshot::save(&names, known, file)
    {
        drive.saved.store(size, Ordering::Relaxed);
        // When saving fails, the older copy stays and the next start only has more to catch up.
        *saved = Some(names.changes);
    }
}

pub(super) struct Worker<'a> {
    pub(super) drive: &'a Drive,
    workers: &'a Workers,
    /// Up to where the names are right. `None` when only reading the whole drive can tell.
    known: &'a Cell<Option<Known>>,
    /// The end of Windows' list at an earlier moment, until all changes before it are surely heard.
    heard: Cell<Option<(Instant, Position)>>,
    /// When the whole drive was looked at last, and how long it took.
    looked: Cell<(Instant, Duration)>,
    /// How long the last changes took to apply.
    applying: Cell<Duration>,
    /// Since the first scan nothing was missed. What that one finds happened while nobody watched.
    is_following: Cell<bool>,
    /// What came and went since the journal was written last.
    pub(super) seen: Mutex<Vec<Seen>>,
}

impl Worker<'_> {
    /// Makes the names right after changes that nobody heard. Reads the whole drive only when it must.
    fn look_everywhere(&self) -> Result<(), ListError> {
        let started = Instant::now();
        self.drive.look_begins();
        // On a busy PC, background work waits at each of the many folders: minutes in place of a second. Until this is
        // done, searches find what is long gone. It is never much, because then the whole drive is read.
        background::end();
        let is_right = self.catch_up();
        background::begin();
        let result = if is_right { Ok(()) } else { self.scan() };
        self.looked.set((Instant::now(), started.elapsed()));
        self.heard.set(None);
        self.note_changes(Vec::new(), !self.is_following.replace(true));
        // Whoever sees that it is ready sees the new numbers too.
        self.drive.size();
        self.drive.scanning.store(false, Ordering::Release);
        self.drive.news.tell();
        result
    }

    /// Looks only at the folders that Windows has noted since the names were right. False when that is not enough.
    fn catch_up(&self) -> bool {
        let Some(known) = self.known.get().filter(|known| now().saturating_sub(known.scanned) < READ_ALL_AFTER) else {
            return false;
        };
        let job = Job::start(events::INDEX_CATCH_UP);
        let changed = journal::changed_since(&self.drive.root, known.until, &|| self.drive.is_stopping());
        let Some((folders, until)) = changed else {
            // A drive that is told to stop needs no scan either, and the job counts as cancelled.
            if !self.drive.is_stopping() {
                job.failed("list_too_short");
            }
            return self.drive.is_stopping();
        };
        let count = folders.len();
        self.look_again(folders);
        if !self.drive.is_stopping() {
            self.known.set(Some(Known { until, ..known }));
            self.drive.is_right_now();
            job.done(Some(count as u64));
        }
        true
    }

    /// Reads the whole drive and corrects the index where it differs.
    fn scan(&self) -> Result<(), ListError> {
        let first = self.count() == 0;
        let job = Job::start(if first { events::INDEX_SCAN } else { events::INDEX_RESCAN });
        self.drive.skipped.store(0, Ordering::Relaxed);
        let until = journal::position(&self.drive.root);
        let result = self.refresh(ROOT, self.drive.root.clone(), true);
        if result.is_ok() && !self.drive.is_stopping() {
            self.known.set(until.map(|until| Known { until, scanned: now() }));
            let mut names = write(&self.drive.names);
            if names.journal.since == 0 {
                names.journal.since = now();
                names.changes += 1;
            }
            drop(names);
            self.drive.is_right_now();
        }
        match result {
            // Dropping the job logs that it was cancelled.
            Ok(()) if self.drive.is_stopping() => {}
            Ok(()) => job.done(Some(self.count() as u64)),
            Err(error) => job.failed(error.code()),
        }
        result
    }

    fn count(&self) -> usize {
        read(&self.drive.names).count()
    }

    pub(super) fn refresh(&self, id: u32, path: PathBuf, everything: bool) -> Result<(), ListError> {
        let (names, not_counted) = (&self.drive.names, AtomicUsize::new(0));
        // Later looks at a forbidden folder must not count it again.
        let whole_drive = id == ROOT && everything;
        let skipped = if whole_drive { &self.drive.skipped } else { &not_counted };
        // One thread alone would need many minutes for a big drive.
        let pool = if whole_drive { self.workers.get() } else { None };
        let stopped = || self.drive.is_stopping();
        let files = Mutex::default();
        // The very first look at a drive finds everything, and nothing of it is news.
        let seen = (read(names).journal.since != 0).then_some(&self.seen);
        let refresh = Refresh {
            names,
            pool: pool.as_deref(),
            skipped,
            stopped: &stopped,
            seen,
            files: whole_drive.then_some(&files),
        };
        let result = refresh.folder(id, path, everything);
        if whole_drive && result.is_ok() && !stopped() {
            write(names).set_links(mem::take(&mut *lock(&files)));
        }
        result
    }

    /// `save` is called now and then, when there is something new.
    fn follow_changes(&self, messages: &Receiver<Message>, save: &mut dyn FnMut()) {
        let mut saved_at = Instant::now();
        // Set when Windows lost some changes and did not say where.
        let mut scan_at: Option<Instant> = None;
        while let Some((overflow, changes, all)) = self.collect(messages, scan_at) {
            let end = (all && scan_at.is_none() && !overflow).then(|| journal::position(&self.drive.root)).flatten();
            if overflow {
                let (ended, took) = self.looked.get();
                scan_at.get_or_insert(ended + took * REST);
            }
            if !changes.is_empty() {
                let (count, started) = (changes.len(), Instant::now());
                let before = read(&self.drive.names).changes;
                self.apply(changes);
                self.applying.set(started.elapsed());
                self.drive.applied(count);
                self.drive.is_right_now();
                if read(&self.drive.names).changes != before {
                    self.drive.news.tell();
                }
            }
            if scan_at.is_some_and(|at| at <= Instant::now()) {
                scan_at = None;
                // A failure means the drive is going away, and the watcher reports that too.
                let _ = self.look_everywhere();
            } else if let Some(end) = end.filter(|_| !self.drive.is_stopping()) {
                // When told to stop, some of the changes may not be in the names.
                self.move_on(end);
            }
            self.pack();
            if saved_at.elapsed() >= SAVE_EVERY {
                saved_at = Instant::now();
                save();
            }
        }
    }

    /// All that was heard until now is in the names, and `end` is the end of Windows' list just before.
    /// What was at the end a while ago is right for sure, because hearing of a change takes a moment.
    fn move_on(&self, end: Position) {
        let now = Instant::now();
        match self.heard.get() {
            Some((at, _)) if now.duration_since(at) < HEARD_AFTER => {}
            before => {
                if let (Some((_, until)), Some(known)) = (before, self.known.get()) {
                    self.known.set(Some(Known { until, ..known }));
                }
                self.heard.set(Some((now, end)));
            }
        }
    }

    /// Sleeps until something changes or `until`, then gathers all changes of a short time.
    /// Also says whether some were lost, and whether this was all there is. `None` when there will be no more.
    fn collect(&self, messages: &Receiver<Message>, until: Option<Instant>) -> Option<(bool, Vec<Change>, bool)> {
        let (mut overflow, mut changes, mut all) = (false, Vec::new(), true);
        let mut next = match until {
            None => Some(messages.recv().ok()?),
            Some(at) => match messages.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Err(RecvTimeoutError::Disconnected) => return None,
                message => message.ok(),
            },
        };
        let unseen = (self.applying.get() * SHARE).clamp(COLLECT_UNSEEN, COLLECT_MOST);
        let until = Instant::now() + if self.drive.is_wanted() { COLLECT } else { unseen };
        while let Some(message) = next {
            match message {
                Message::Stop | Message::WatchEnded => return None,
                Message::Wanted => {
                    all = false;
                    break;
                }
                Message::Heard(Heard::Ready) => {}
                Message::Heard(Heard::Overflow) => overflow = true,
                Message::Heard(Heard::Changes(more)) => changes.extend(more),
            }
            next = messages.recv_timeout(until.saturating_duration_since(Instant::now())).ok();
        }
        Some((overflow, changes, all))
    }

    fn pack(&self) {
        let names = read(&self.drive.names);
        if names.removed > MANY_REMOVED + names.count() / 4 {
            // Copying needs no write lock, so searches go on meanwhile.
            let packed: Names = names.compact();
            drop(names);
            *write(&self.drive.names) = packed;
        }
    }
}
