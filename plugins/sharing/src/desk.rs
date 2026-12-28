//! Where requests of other devices wait for the user's answer, and how the app hears about them.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use backend_core::operations::received::received_name;
use plugin_api::sharing::{Kind, Nearby, Request, Step};

use crate::files::{Code, Unfinished, has_room};

/// The app hears about progress this often. More would only cost time.
pub const BETWEEN: Duration = Duration::from_millis(100);
/// Names that are shown. The rest is only counted.
const SHOWN: usize = 5;
pub const MOST_FILES: usize = 1000;

/// Sends one event to the app.
pub type Tell<'a> = &'a (dyn Fn(Nearby) + Sync);

/// The open requests of all devices, with the answers that are there.
#[derive(Default)]
pub struct Desk {
    next: AtomicU64,
    open: Mutex<HashMap<u64, Option<bool>>>,
}

impl Desk {
    /// The user's answer. A request that is gone already is ignored.
    pub fn answer(&self, request: u64, accept: bool) {
        if let Some(answer) = self.lock().get_mut(&request) {
            *answer = Some(accept);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Option<bool>>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A file that another device wants to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    pub name: String,
    pub size: u64,
}

/// One request, from the question to the last file. Tells the app how it ended, whatever happens.
pub struct Incoming<'a> {
    id: u64,
    desk: &'a Desk,
    tell: Tell<'a>,
    into: PathBuf,
    files: Vec<Offered>,
    saved: u64,
    first: Option<PathBuf>,
    total: u64,
    done: u64,
    told: Instant,
    ended: bool,
}

impl<'a> Incoming<'a> {
    /// Shows the request to the user. Fails when it could not be saved anyway.
    pub fn ask(
        desk: &'a Desk,
        tell: Tell<'a>,
        into: &Path,
        (from, kind, code): (&str, Kind, &str),
        files: Vec<Offered>,
    ) -> Result<Self, Code> {
        if files.is_empty() || files.len() > MOST_FILES {
            return Err("too_many");
        }
        let total = files.iter().try_fold(0_u64, |sum, file| sum.checked_add(file.size)).ok_or("disk_full")?;
        if !has_room(into, total) {
            return Err("disk_full");
        }
        let id = desk.next.fetch_add(1, Ordering::Relaxed) + 1;
        desk.lock().insert(id, None);
        tell(Nearby::Request(Request {
            id,
            from: from.into(),
            kind,
            code: code.into(),
            names: files.iter().take(SHOWN).map(|file| received_name(&file.name)).collect(),
            count: files.len() as u64,
            bytes: total,
        }));
        Ok(Self {
            id,
            desk,
            tell,
            into: into.into(),
            files,
            saved: 0,
            first: None,
            total,
            done: 0,
            told: Instant::now(),
            ended: false,
        })
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    /// `None` until the user has said something. A "no" can also come later.
    pub fn answer(&self) -> Option<bool> {
        self.desk.lock().get(&self.id).copied().flatten()
    }

    pub fn is_stopped(&self) -> bool {
        self.answer() != Some(true)
    }

    pub fn files(&self) -> &[Offered] {
        &self.files
    }

    /// Starts one of the files. Only after a "yes".
    pub fn begin(&self, file: usize) -> Result<Unfinished, Code> {
        if self.is_stopped() {
            return Err("cancelled");
        }
        let file = self.files.get(file).ok_or("damaged")?;
        Unfinished::begin(&self.into, &file.name, file.size)
    }

    /// Counts bytes that were written.
    pub fn moved(&mut self, bytes: usize) {
        self.done += bytes as u64;
        if self.told.elapsed() >= BETWEEN {
            self.told = Instant::now();
            self.step(Step::Moving { done: self.done, total: self.total });
        }
    }

    /// Keeps a file that is whole. True after the last one.
    pub fn keep(&mut self, file: Unfinished) -> Result<bool, Code> {
        let path = file.finish()?;
        self.first.get_or_insert(path);
        self.saved += 1;
        let last = self.saved == self.files.len() as u64;
        if last {
            let first = self.first.take();
            self.end(Step::Done { files: self.saved, first });
        }
        Ok(last)
    }

    pub fn fail(&mut self, code: Code) {
        self.end(Step::Failed(code.into()));
    }

    pub fn has_ended(&self) -> bool {
        self.ended
    }

    fn end(&mut self, step: Step) {
        if !std::mem::replace(&mut self.ended, true) {
            self.step(step);
        }
    }

    fn step(&self, step: Step) {
        (self.tell)(Nearby::Receiving { request: self.id, step });
    }
}

impl Drop for Incoming<'_> {
    fn drop(&mut self) {
        self.fail("connection_lost");
        self.desk.lock().remove(&self.id);
    }
}

#[cfg(test)]
#[path = "../tests/unit/desk.rs"]
mod tests;
