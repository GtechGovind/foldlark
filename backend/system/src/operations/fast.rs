//! Copies without Windows' copy engine: several files at once, and large ones from where an earlier try stopped.
//!
//! Every file has a temporary name until it is complete. What this does not know well, such as links and files that
//! are only online, goes to Windows' engine, and nobody has to choose.

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
};

use super::{
    OperationError, Outcome, Progress, Signals, Transfer,
    care::{Care, Quiet},
    fast_file::Copier,
    partial::Look,
    perform::{Runner, Step},
    signals::Gate,
};
use crate::drives::{Speed, WorkDrive, work_drive};

/// How often the caller hears about progress and is asked whether to stop.
pub(super) const TICK: Duration = Duration::from_millis(100);
/// Files copied at once. More of them were not faster.
const FAST: usize = 8;
const FAR: usize = 4;
/// So that the drive has time for others.
const QUIET: usize = 2;

/// Something inside a copied folder that did not work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inside {
    /// The place of its folder in the given list.
    pub index: usize,
    pub from: ItemPath,
    pub to: ItemPath,
    pub reason: OperationError,
}

/// How a copy ended.
#[derive(Debug, Default)]
pub struct Copied {
    /// For each given item.
    pub outcomes: Vec<Outcome>,
    /// Each file that did not work, for the folders with a failure. The rest of such a folder was copied.
    pub inside: Vec<Inside>,
}

/// A file or folder to make: which of the given items it belongs to, and its path inside that one.
pub(super) struct Entry {
    pub index: usize,
    /// Empty for the given item itself.
    pub inside: Box<Path>,
    pub look: Look,
    pub attributes: u32,
}

/// Everything there is to do, found before anything is written.
pub(super) struct Found<'a> {
    pub list: &'a [Transfer],
    pub care: Care,
    /// Each original is removed when its copy is complete.
    pub moving: bool,
    /// The long form of both paths of every item.
    pub paths: Vec<(PathBuf, PathBuf)>,
    /// Each after the folder it is in.
    pub folders: Vec<Entry>,
    pub files: Vec<Entry>,
    pub for_windows: Vec<Entry>,
    pub copied: Copied,
}

/// What the copying threads tell the caller's thread.
enum Message {
    /// A given file is complete, here.
    Placed(usize, PathBuf),
    /// This one did not work, by its place in `Found::files`.
    Failed(usize, OperationError),
}

/// Copies every item of `list` and says how each one ended. With `moving` the originals go, one after the other.
/// See [`super::run`].
pub fn copy(
    list: &[Transfer],
    care: Care,
    moving: bool,
    signals: Signals<'_>,
    report: &mut dyn FnMut(Progress),
) -> Result<Copied, OperationError> {
    let mut found = Found {
        list,
        care,
        moving,
        paths: Vec::with_capacity(list.len()),
        folders: Vec::new(),
        files: Vec::new(),
        for_windows: Vec::new(),
        copied: Copied { outcomes: vec![Outcome { now_at: None, failed: None }; list.len()], inside: Vec::new() },
    };
    let gate = Gate::default();
    let mut last = Progress::default();
    found.look(&gate, signals, &mut last, report);
    let mut folders = Vec::new();
    if !found.files.is_empty() || !found.folders.is_empty() {
        let job = Job::start(events::OPERATION_FAST_COPY);
        found.make_folders(&gate, signals, &mut last);
        folders = found.folder_dates();
        found.spread();
        found.copy_files(&gate, signals, &mut last, report);
        let failed = found.copied.outcomes.iter().find_map(|outcome| outcome.failed);
        match failed {
            _ if gate.is_stopped() && failed.is_none_or(|reason| reason == OperationError::Cancelled) => drop(job),
            Some(reason) if last.items_done == 0 => job.failed(reason.code()),
            _ => job.done(Some(last.items_done)),
        }
    }
    found.give_to_windows(signals, &last, report)?;
    found.finish_folders(&folders, &gate);
    Ok(found.copied)
}

impl Found<'_> {
    /// Orders the files so that those side by side are in different folders: the first of each folder, then the second
    /// of each. Threads that make files in the same folder wait for each other, which took more than twice as long.
    fn spread(&mut self) {
        if self.threads() == 1 {
            // Such a drive is faster with one folder after the other.
            return;
        }
        let files = std::mem::take(&mut self.files);
        let mut before = 0;
        let mut ranked: Vec<(usize, Entry)> = Vec::with_capacity(files.len());
        for file in files {
            // The walk found the files of a folder one after the other. The given ones have no folder here.
            let is_beside = |last: &Entry| match (last.inside.parent(), file.inside.parent()) {
                (Some(last_in), Some(is_in)) => last.index == file.index && last_in == is_in,
                (last_in, is_in) => last_in == is_in,
            };
            before = if ranked.last().is_some_and(|(_, last)| is_beside(last)) { before + 1 } else { 0 };
            ranked.push((before, file));
        }
        ranked.sort_by_key(|(before, _)| *before);
        self.files = ranked.into_iter().map(|(_, file)| file).collect();
    }

    fn copy_files(
        &mut self,
        gate: &Gate,
        signals: Signals<'_>,
        progress: &mut Progress,
        report: &mut dyn FnMut(Progress),
    ) {
        let copier =
            Copier { gate, care: self.care, moving: self.moving, clones: self.is_cloned(), bytes: AtomicU64::new(0) };
        let checking = copier.compares().then(|| Job::start(events::OPERATION_VERIFY));
        let (next, done) = (AtomicUsize::new(0), AtomicU64::new(0));
        let (messages, inbox) = channel();
        let (files, paths, list) = (&self.files, &self.paths, self.list);
        let mut heard = Vec::new();
        let quiet = self.care.quiet;
        let work = &|messages: Sender<Message>| {
            while gate.pass() {
                let place = next.fetch_add(1, Ordering::Relaxed);
                let Some(file) = files.get(place) else { return };
                let (from, to) = &paths[file.index];
                let (from, to) = (at(from, &file.inside), at(to, &file.inside));
                let is_given = file.inside.as_os_str().is_empty();
                let replace = is_given && list[file.index].replace;
                let message = match copier.copy(&from, &to, file.look, file.attributes, replace) {
                    Ok(place) => {
                        done.fetch_add(1, Ordering::Relaxed);
                        // Only the names of the given items are of interest.
                        if !is_given {
                            continue;
                        }
                        Message::Placed(file.index, place)
                    }
                    // What was not finished is found below.
                    Err(OperationError::Cancelled) => return,
                    Err(reason) => {
                        // The same would happen to every other file.
                        if reason.ends_all() {
                            gate.stop();
                        }
                        Message::Failed(place, reason)
                    }
                };
                // The receiver waits until all threads have ended.
                let _ = messages.send(message);
            }
        };
        thread::scope(|scope| {
            let count = self.threads().min(files.len());
            let started = (0..count).filter(|_| {
                let messages = messages.clone();
                thread::Builder::new()
                    .name("copy".into())
                    .spawn_scoped(scope, move || {
                        let _quiet = Quiet::new(quiet);
                        gate.work(|| work(messages));
                    })
                    .is_ok()
            });
            if started.count() == 0 && count > 0 {
                // Windows has no thread left for us. Then it happens here, without progress.
                work(messages.clone());
            }
            drop(messages);
            let before = progress.items_done;
            let mut next_report = Instant::now() + TICK;
            loop {
                // Asked before the inbox, so that nothing is left in it when it is found empty.
                let mut is_still = gate.is_still();
                let ended = match inbox.recv_timeout(next_report.saturating_duration_since(Instant::now())) {
                    Ok(message) => {
                        if let Message::Failed(at, reason) = &message {
                            progress.failures.push((files[*at].index, *reason));
                        }
                        heard.push(message);
                        is_still = false;
                        false
                    }
                    Err(RecvTimeoutError::Timeout) => false,
                    Err(RecvTimeoutError::Disconnected) => true,
                };
                if ended || Instant::now() >= next_report {
                    gate.follow(signals);
                    progress.items_done = before + done.load(Ordering::Relaxed);
                    progress.bytes_done = copier.bytes_done();
                    report(Progress { failures: std::mem::take(&mut progress.failures), ..*progress });
                    if is_still {
                        (signals.rest)();
                        gate.follow(signals);
                    }
                    next_report = Instant::now() + TICK;
                }
                if ended {
                    break;
                }
            }
        });
        if let Some(job) = checking {
            let is_bad = |message: &Message| matches!(message, Message::Failed(_, OperationError::VerifyFailed));
            match gate.is_stopped() {
                _ if heard.iter().any(is_bad) => job.failed(OperationError::VerifyFailed.code()),
                true => drop(job),
                false => job.done(Some(done.load(Ordering::Relaxed))),
            }
        }
        self.settle(heard, done.into_inner());
    }

    /// Writes down how the files ended.
    fn settle(&mut self, heard: Vec<Message>, done: u64) {
        let ended = done as usize + heard.iter().filter(|message| matches!(message, Message::Failed(..))).count();
        for message in heard {
            match message {
                Message::Placed(index, place) => {
                    self.copied.outcomes[index].now_at = Some(renamed(&self.list[index].to, &place));
                }
                Message::Failed(at, reason) => {
                    let (index, inside) = (self.files[at].index, self.files[at].inside.clone());
                    self.record(index, &inside, reason);
                }
            }
        }
        if ended < self.files.len() {
            // Stopped. Nobody knows which files of a folder are missing, so none of them is called complete.
            for file in &self.files {
                let outcome = &mut self.copied.outcomes[file.index];
                let is_done = file.inside.as_os_str().is_empty() && outcome.now_at.is_some();
                if !is_done {
                    outcome.failed.get_or_insert(OperationError::Cancelled);
                }
            }
        }
    }

    fn give_to_windows(
        &mut self,
        signals: Signals<'_>,
        before: &Progress,
        report: &mut dyn FnMut(Progress),
    ) -> Result<(), OperationError> {
        if self.for_windows.is_empty() {
            for outcome in self.copied.outcomes.iter_mut().filter(|outcome| outcome.now_at.is_none()) {
                // Folders that a stop came before.
                outcome.failed.get_or_insert(OperationError::Cancelled);
            }
            return Ok(());
        }
        let transfer = |entry: &Entry| {
            let Transfer { from, to, replace } = &self.list[entry.index];
            let is_given = entry.inside.as_os_str().is_empty();
            Transfer { from: at(from, &entry.inside), to: at(to, &entry.inside), replace: *replace && is_given }
        };
        let rest: Vec<Transfer> = self.for_windows.iter().map(transfer).collect();
        let steps: Vec<(usize, Step<'_>)> =
            rest.iter().map(if self.moving { Step::Move } else { Step::Copy }).enumerate().collect();
        let known = self.for_windows.len() as u64;
        let mut report = |now: Progress| {
            let failures = now.failures.iter().map(|(at, reason)| (self.for_windows[*at].index, *reason)).collect();
            report(Progress {
                items_done: before.items_done + now.items_done,
                items_total: (before.items_total - known) + now.items_total.max(known),
                bytes_done: before.bytes_done + now.bytes_done,
                bytes_total: before.bytes_total + now.bytes_total,
                failures,
            });
        };
        let mut runner = Runner::new(rest.len(), self.care, signals, &mut report);
        runner.run(&steps)?;
        let outcomes = runner.finish();
        for (at, outcome) in outcomes.into_iter().enumerate() {
            let (index, inside) = (self.for_windows[at].index, self.for_windows[at].inside.clone());
            if inside.as_os_str().is_empty() {
                self.copied.outcomes[index] = outcome;
            } else if let Some(reason) = outcome.failed {
                self.record(index, &inside, reason);
            }
        }
        for outcome in self.copied.outcomes.iter_mut().filter(|outcome| outcome.now_at.is_none()) {
            outcome.failed.get_or_insert(OperationError::Cancelled);
        }
        Ok(())
    }

    /// Whether the dates of folders must stay.
    pub(super) fn is_exact(&self) -> bool {
        self.care.exact || self.moving
    }

    /// How many files at once suit the drives.
    fn threads(&self) -> usize {
        let drives = self.drives();
        let speeds = || drives.iter().flat_map(|(from, to)| [from, to]).map(|drive| drive.speed);
        match () {
            _ if drives.is_empty() || speeds().any(|speed| speed == Speed::Slow) => 1,
            _ if self.care.quiet => QUIET,
            _ if speeds().any(|speed| speed == Speed::Far) => FAR,
            _ => FAST,
        }
    }

    /// Whether the drive makes a copy by only noting it down. Windows does that at once, whatever the size.
    fn is_cloned(&self) -> bool {
        self.drives().first().is_some_and(|(from, to)| from.root == to.root && from.clones())
    }

    /// The drives of the first item. The others are nearly always beside it.
    fn drives(&self) -> Vec<(WorkDrive, WorkDrive)> {
        let first = self.files.first().map(|file| &self.paths[file.index]);
        first.and_then(|(from, to)| Some((work_drive(from)?, work_drive(to)?))).into_iter().collect()
    }
}

/// `inside` within `root`. Joining nothing would add a `\` at the end.
pub(super) fn at(root: &Path, inside: &Path) -> PathBuf {
    if inside.as_os_str().is_empty() { root.to_owned() } else { root.join(inside) }
}

/// The place as the caller writes it: only the name can differ.
fn renamed(planned: &Path, place: &Path) -> PathBuf {
    place.file_name().map_or_else(|| planned.to_owned(), |name| planned.with_file_name(name))
}

#[cfg(test)]
#[path = "../../tests/unit/operations/fast.rs"]
mod tests;
