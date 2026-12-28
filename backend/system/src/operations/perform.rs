//! Runs one batch in Windows' copy engine and collects what happened to every item.

use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    slice::Chunks,
    sync::{
        Arc,
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use backend_core::items::ItemKind;
use windows::Win32::{
    System::Com::{CLSCTX_ALL, CoCreateInstance},
    UI::Shell::{
        FILEOPERATION_FLAGS, FOF_NO_CONNECTED_ELEMENTS, FOF_NO_UI, FOF_RENAMEONCOLLISION, FOFX_NOCOPYHOOKS,
        FOFX_RECYCLEONDELETE, FileOperation, IFileOperation,
    },
};

use super::{
    OperationError, Outcome, Progress, Transfer,
    care::{Care, Quiet},
    com::start_com_thread,
    listener::{ItemListener, JobListener},
    prepare::Prepare,
    signals::{Gate, Signals},
};

/// How often the caller hears about progress and is asked whether to stop.
const TICK: Duration = Duration::from_millis(100);

/// One thing for Windows to do.
#[derive(Clone, Copy)]
pub(super) enum Step<'a> {
    Copy(&'a Transfer),
    Move(&'a Transfer),
    Restore { in_bin: &'a Path, to: &'a Path },
    Rename { item: &'a Path, name: &'a OsStr },
    Create { path: &'a Path, kind: ItemKind },
    Recycle { item: &'a Path },
    Delete { item: &'a Path },
}

impl Step<'_> {
    /// Whether a stop may have left this one half done, for steps that have reported something.
    ///
    /// A copied folder counts as half done, because nothing shows that it is complete.
    fn may_be_unfinished(&self) -> bool {
        match self {
            Self::Copy(item) => item.from.is_dir(),
            Self::Move(item) => fs::symlink_metadata(&item.from).is_ok(),
            Self::Restore { in_bin: old, .. } | Self::Recycle { item: old } | Self::Delete { item: old } => {
                fs::symlink_metadata(old).is_ok()
            }
            Self::Rename { .. } | Self::Create { .. } => false,
        }
    }
}

/// What the COM thread tells the caller's thread.
pub(super) enum Message {
    Amount {
        items_done: u64,
        items_total: u64,
        bytes_done: u64,
        bytes_total: u64,
    },
    /// Moved without the copy engine, so its numbers do not include this one.
    Moved {
        index: usize,
        now_at: PathBuf,
    },
    Item {
        index: usize,
        now_at: Option<PathBuf>,
        failed: Option<OperationError>,
    },
    Ended(Result<(), OperationError>),
}

/// Runs batches one after the other, and keeps one list of outcomes for all of them.
pub(super) struct Runner<'a> {
    outcomes: Vec<Option<Outcome>>,
    /// The item we heard about last. Windows works through the list in order.
    last: Option<usize>,
    /// What earlier batches finished, so the numbers never go back.
    before: Progress,
    now: Progress,
    care: Care,
    signals: Signals<'a>,
    report: &'a mut dyn FnMut(Progress),
}

impl<'a> Runner<'a> {
    pub fn new(items: usize, care: Care, signals: Signals<'a>, report: &'a mut dyn FnMut(Progress)) -> Self {
        Self {
            outcomes: vec![None; items],
            last: None,
            before: Progress::default(),
            now: Progress::default(),
            care,
            signals,
            report,
        }
    }

    /// Does `steps` on a COM thread. Each has its position in the caller's list.
    pub fn run(&mut self, steps: &[(usize, Step<'_>)]) -> Result<(), OperationError> {
        if steps.is_empty() || (self.signals.stopped)() {
            return Ok(());
        }
        // Windows compares the bin with a whole batch. When one of its items is too big, it deletes the
        // others for good and calls that recycling. So for the bin every item is a batch of its own.
        let recycle = matches!(steps[0].1, Step::Recycle { .. });
        let mut batches = steps.chunks(if recycle { 1 } else { steps.len() });
        let gate = Arc::new(Gate::default());
        let (messages, inbox) = channel();
        thread::scope(|scope| {
            let worker = Worker { gate: gate.clone(), messages, recycle };
            let (to_do, is_quiet) = (batches.clone(), self.care.quiet);
            start_com_thread(scope, move || {
                let _quiet = Quiet::new(is_quiet);
                worker.gate.work(|| worker.perform(to_do));
            })?;
            let mut next_report = Instant::now() + TICK;
            while batches.len() > 0 {
                gate.follow(self.signals);
                // Asked before the inbox, so that nothing is left in it when it is found empty.
                let is_still = gate.is_still();
                match inbox.recv_timeout(next_report.saturating_duration_since(Instant::now())) {
                    Ok(Message::Ended(result)) => {
                        let batch = batches.next().unwrap_or_default();
                        self.end_batch(batch, result, gate.is_stopped());
                    }
                    Ok(message) => self.take(message),
                    Err(RecvTimeoutError::Timeout) => {
                        self.send_report();
                        if is_still {
                            (self.signals.rest)();
                        }
                        next_report = Instant::now() + TICK;
                    }
                    Err(RecvTimeoutError::Disconnected) => return Err(OperationError::Failed),
                }
            }
            self.send_report();
            Ok(())
        })
    }

    /// The outcome of every item. What no batch reached counts as cancelled.
    pub fn finish(&mut self) -> Vec<Outcome> {
        let missing = || Outcome { now_at: None, failed: Some(OperationError::Cancelled) };
        std::mem::take(&mut self.outcomes).into_iter().map(|outcome| outcome.unwrap_or_else(missing)).collect()
    }

    fn take(&mut self, message: Message) {
        match message {
            Message::Amount { items_done, items_total, bytes_done, bytes_total } => {
                self.now.items_done = self.before.items_done + items_done;
                // Batches that come later are not in Windows' number yet.
                let known = self.outcomes.len() as u64;
                self.now.items_total = (self.before.items_total + items_total).max(known);
                self.now.bytes_done = self.before.bytes_done + bytes_done;
                self.now.bytes_total = self.before.bytes_total + bytes_total;
            }
            Message::Moved { index, now_at } => {
                self.before.items_done += 1;
                self.before.items_total += 1;
                self.now.items_done += 1;
                self.now.items_total = self.now.items_total.max(self.outcomes.len() as u64);
                self.take(Message::Item { index, now_at: Some(now_at), failed: None });
            }
            Message::Item { index, now_at, failed } => {
                // A folder also reports what is inside, after its own line. So the first place is
                // the folder's own, and the first failure is the one worth showing.
                self.last = Some(index);
                let outcome = self.outcomes[index].get_or_insert(Outcome { now_at: None, failed: None });
                outcome.now_at = outcome.now_at.take().or(now_at);
                if let (Some(reason), None) = (failed, outcome.failed) {
                    outcome.failed = failed;
                    if reason != OperationError::Cancelled {
                        self.now.failures.push((index, reason));
                    }
                }
            }
            Message::Ended(_) => {}
        }
    }

    /// Gives an outcome to the items Windows said nothing about, or not everything.
    fn end_batch(&mut self, steps: &[(usize, Step<'_>)], result: Result<(), OperationError>, stopped: bool) {
        let reason = match result {
            _ if stopped => OperationError::Cancelled,
            Err(reason) => reason,
            Ok(()) => OperationError::Failed,
        };
        for (index, step) in steps {
            let missing = match &self.outcomes[*index] {
                None => Some(reason),
                Some(Outcome { failed: Some(_), .. }) => None,
                // Windows reports a folder when it starts on it, and does not say that it was cut off.
                Some(_) if stopped && result.is_err() && self.last == Some(*index) && step.may_be_unfinished() => {
                    Some(reason)
                }
                Some(Outcome { now_at: None, .. }) if matches!(step, Step::Recycle { .. }) => {
                    Some(OperationError::DeletedForGood)
                }
                Some(_) => None,
            };
            if missing.is_some() {
                self.take(Message::Item { index: *index, now_at: None, failed: missing });
            }
        }
        let Progress { items_done, bytes_done, .. } = self.now;
        self.before =
            Progress { items_done, items_total: items_done, bytes_done, bytes_total: bytes_done, failures: Vec::new() };
    }

    fn send_report(&mut self) {
        let failures = std::mem::take(&mut self.now.failures);
        (self.report)(Progress { failures, ..self.now });
    }
}

/// The COM thread's side of a job.
struct Worker {
    gate: Arc<Gate>,
    messages: Sender<Message>,
    recycle: bool,
}

impl Worker {
    fn perform(&self, batches: Chunks<'_, (usize, Step<'_>)>) {
        let mut prepare = Prepare::new(&self.gate);
        for batch in batches {
            let result = self.perform_batch(&mut prepare, batch);
            // The receiver waits for one of these for every batch.
            let _ = self.messages.send(Message::Ended(result));
        }
    }

    fn perform_batch(&self, prepare: &mut Prepare<'_>, steps: &[(usize, Step<'_>)]) -> Result<(), OperationError> {
        if !self.gate.pass() {
            return Err(OperationError::Cancelled);
        }
        // SAFETY: this runs on a COM thread, and the class and interface belong together.
        let engine: IFileOperation = unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_ALL)? };
        let dialog = JobListener { gate: self.gate.clone(), messages: self.messages.clone() }.into_dialog();
        // SAFETY: `engine` and `dialog` are alive, and both stay on this thread.
        unsafe {
            engine.SetOperationFlags(flags(self.recycle))?;
            engine.SetProgressDialog(&dialog)?;
        }
        let mut added = false;
        for (index, step) in steps {
            if !self.gate.pass() {
                return Ok(());
            }
            let messages = self.messages.clone();
            let sink = ItemListener { index: *index, must_recycle: self.recycle, replaces: None, messages };
            match prepare.add(&engine, *step, sink) {
                Ok(to_do) => added |= to_do,
                Err(reason) => {
                    // The receiver is waiting until `Ended`.
                    let _ = self.messages.send(Message::Item { index: *index, now_at: None, failed: Some(reason) });
                }
            }
        }
        if added {
            // SAFETY: everything the engine was given is counted, so it lives long enough.
            let aborted = unsafe {
                engine.PerformOperations()?;
                engine.GetAnyOperationsAborted()?
            };
            if aborted.as_bool() {
                return Err(OperationError::Cancelled);
            }
        }
        Ok(())
    }
}

/// Never any window or question, and no code from other programs inside our process.
fn flags(recycle: bool) -> FILEOPERATION_FLAGS {
    // We check names first. If one is taken in between, Windows picks a free name, never replaces.
    let flags = FOF_NO_UI | FOF_RENAMEONCOLLISION | FOF_NO_CONNECTED_ELEMENTS | FOFX_NOCOPYHOOKS;
    if recycle { flags | FOFX_RECYCLEONDELETE } else { flags }
}
