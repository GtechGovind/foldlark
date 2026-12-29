//! Where requests of other devices wait for the user's answer, and how the app hears about them.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use backend_core::operations::received::received_name;
use plugin_api::sharing::{Kind, Met, Nearby, Request, Step};

use crate::files::{Code, Earlier, Kept, Token, Unfinished, has_room};

/// The app hears about progress this often. More would only cost time.
pub const BETWEEN: Duration = Duration::from_millis(100);
/// Names that are shown. The rest is only counted.
const SHOWN: usize = 5;
pub const MOST_FILES: usize = 1000;
/// How long an older connection with the same files may take to end.
const REPLACE_LIMIT: Duration = Duration::from_secs(5);

/// Sends one event to the app.
pub type Tell<'a> = &'a (dyn Fn(Nearby) + Sync);

/// The open requests of all devices, with the answers that are there.
#[derive(Default)]
pub struct Desk {
    next: AtomicU64,
    open: Mutex<HashMap<u64, Open>>,
    /// Files of connections that broke.
    pub kept: Kept,
}

#[derive(Default)]
struct Open {
    answer: Option<bool>,
    tokens: Vec<Token>,
    /// The same files come again over another connection, so this one must be broken.
    is_replaced: bool,
}

impl Desk {
    pub fn new(kept: Kept) -> Self {
        Self { kept, ..Self::default() }
    }

    /// The user's answer. A request that is gone already is ignored.
    pub fn answer(&self, request: u64, accept: bool) {
        if let Some(open) = self.lock().get_mut(&request) {
            open.answer = Some(accept);
        }
    }

    /// Ends older requests with one of these files, so that what they have is free for `request`.
    fn replace(&self, request: u64, files: &[Offered]) {
        let end = Instant::now() + REPLACE_LIMIT;
        let is_older = |(id, open): (&u64, &mut Open)| {
            let is_older =
                *id < request && files.iter().flat_map(|file| file.token).any(|one| open.tokens.contains(&one));
            open.is_replaced |= is_older;
            is_older
        };
        while self.lock().iter_mut().map(is_older).fold(false, |any, one| any | one) && Instant::now() < end {
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Open>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A file that another device wants to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    pub name: String,
    pub size: u64,
    /// With one it can go on after a break.
    pub token: Option<Token>,
}

/// Who wants to send, and the code on both screens.
pub struct From<'a> {
    pub name: &'a str,
    pub kind: Kind,
    pub code: &'a str,
    pub met: Met,
}

/// Where a file of a request is.
enum Place {
    /// Not here, or not all of it.
    Coming,
    /// It came whole before the connection broke, and the other side has not heard so yet.
    Earlier(PathBuf),
    Here(PathBuf),
}

/// One request, from the question to the last file. Tells the app how it ended, whatever happens.
pub struct Incoming<'a> {
    id: u64,
    desk: &'a Desk,
    tell: Tell<'a>,
    into: PathBuf,
    files: Vec<Offered>,
    places: Vec<Place>,
    /// Files of which a part is here and nothing comes right now.
    resting: HashMap<usize, Unfinished>,
    /// The user said yes, and [`Self::go_on`] was called.
    has_begun: bool,
    total: u64,
    done: u64,
    told: Instant,
    ended: bool,
}

impl<'a> Incoming<'a> {
    /// Shows the request to the user. Fails when it could not be saved anyway.
    pub fn ask(desk: &'a Desk, tell: Tell<'a>, into: &Path, from: From, mut files: Vec<Offered>) -> Result<Self, Code> {
        if files.is_empty() || files.len() > MOST_FILES {
            return Err("too_many");
        }
        let mut seen = HashSet::new();
        for file in &mut files {
            // The same file twice would count twice, and only one of them could go on.
            file.token = file.token.filter(|token| seen.insert(*token));
        }
        let total = files.iter().try_fold(0_u64, |sum, file| sum.checked_add(file.size)).ok_or("disk_full")?;
        let there = desk.kept.find(&tokens(&files)).into_iter().flatten().map(|file| file.bytes).sum();
        if !has_room(into, total.saturating_sub(there)) {
            return Err("disk_full");
        }
        let id = desk.next.fetch_add(1, Ordering::Relaxed) + 1;
        desk.lock().insert(id, Open { tokens: seen.into_iter().collect(), ..Open::default() });
        tell(Nearby::Request(Request {
            id,
            from: from.name.into(),
            kind: from.kind,
            code: from.code.into(),
            met: from.met,
            names: files.iter().take(SHOWN).map(|file| received_name(&file.name)).collect(),
            count: files.len() as u64,
            bytes: total,
        }));
        Ok(Self {
            id,
            desk,
            tell,
            into: into.into(),
            places: files.iter().map(|_| Place::Coming).collect(),
            files,
            resting: HashMap::new(),
            has_begun: false,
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
        self.desk.lock().get(&self.id).and_then(|open| open.answer)
    }

    /// The same files come again, so nothing more comes here.
    pub fn is_replaced(&self) -> bool {
        self.desk.lock().get(&self.id).is_some_and(|open| open.is_replaced)
    }

    pub fn is_stopped(&self) -> bool {
        self.answer() != Some(true)
    }

    pub fn files(&self) -> &[Offered] {
        &self.files
    }

    /// Looks for what came before a break. Call it once, after the "yes". Gives how much of each file is here.
    pub fn go_on(&mut self) -> Vec<u64> {
        self.desk.replace(self.id, &self.files);
        self.has_begun = true;
        for (number, earlier) in self.desk.kept.find(&tokens(&self.files)).into_iter().enumerate() {
            let Some(Earlier { path, bytes, is_whole }) = earlier else { continue };
            let file = &self.files[number];
            if is_whole {
                if bytes == file.size {
                    self.places[number] = Place::Earlier(path);
                }
            } else if let Some(part) = Unfinished::go_on(&path, &file.name, file.size, bytes) {
                self.resting.insert(number, part);
            }
        }
        let here: Vec<_> = (0..self.files.len()).map(|number| self.arrived(number)).collect();
        self.done = here.iter().sum();
        if self.done > 0 {
            self.step(Step::Moving { done: self.done, total: self.total });
        }
        here
    }

    /// Starts one of the files, or goes on with it. Only after a "yes".
    pub fn begin(&mut self, number: usize) -> Result<Unfinished, Code> {
        if self.is_stopped() {
            return Err("cancelled");
        }
        let file = self.files.get(number).filter(|_| !self.is_whole(number)).ok_or("damaged")?;
        self.resting.remove(&number).map_or_else(|| Unfinished::begin(&self.into, &file.name, file.size), Ok)
    }

    /// Nothing more of this file comes for now.
    pub fn rest(&mut self, number: usize, file: Unfinished) {
        self.resting.insert(number, file);
    }

    /// How much of a file is here, unless it is coming right now.
    pub fn arrived(&self, number: usize) -> u64 {
        match self.places.get(number) {
            Some(Place::Earlier(_) | Place::Here(_)) => self.files[number].size,
            _ => self.resting.get(&number).map_or(0, Unfinished::arrived),
        }
    }

    pub fn is_whole(&self, number: usize) -> bool {
        !matches!(self.places.get(number), None | Some(Place::Coming))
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
    pub fn keep(&mut self, number: usize, file: Unfinished) -> Result<bool, Code> {
        self.places[number] = Place::Here(file.finish()?);
        Ok(self.end_if_all())
    }

    /// The other side knows now that this file came earlier. True after the last one.
    pub fn confirm(&mut self, number: usize) -> Result<bool, Code> {
        let place = self.places.get_mut(number).ok_or("damaged")?;
        let Place::Earlier(path) = place else { return Err("damaged") };
        *place = Place::Here(std::mem::take(path));
        Ok(self.end_if_all())
    }

    fn end_if_all(&mut self) -> bool {
        let is_all = self.places.iter().all(|place| matches!(place, Place::Here(_)));
        if is_all {
            let first = self.places.iter().find_map(|place| match place {
                Place::Here(path) => Some(path.clone()),
                _ => None,
            });
            self.desk.kept.forget(&tokens(&self.files));
            self.end(Step::Done { files: self.files.len() as u64, first });
        }
        is_all
    }

    /// With "connection_lost" everything that has a token stays, for the next time.
    pub fn fail(&mut self, code: Code) {
        if self.ended {
            return;
        }
        let is_kept = self.has_begun && code == "connection_lost" && self.leave();
        if self.has_begun && !is_kept {
            self.desk.kept.forget(&tokens(&self.files));
        }
        self.resting.clear();
        self.end(Step::Failed(if is_kept { "can_go_on" } else { code }.into()));
    }

    /// False when there is nothing to go on with.
    fn leave(&mut self) -> bool {
        let mut left = Vec::new();
        for (number, file) in self.files.iter().enumerate() {
            let Some(token) = file.token else { continue };
            let earlier = match &self.places[number] {
                Place::Earlier(path) | Place::Here(path) => {
                    Some(Earlier { path: path.clone(), bytes: file.size, is_whole: true })
                }
                Place::Coming => self.resting.remove(&number).and_then(Unfinished::keep),
            };
            left.extend(earlier.map(|earlier| (token, earlier)));
        }
        !left.is_empty() && self.desk.kept.keep(left)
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

fn tokens(files: &[Offered]) -> Vec<Option<Token>> {
    files.iter().map(|file| file.token).collect()
}

#[cfg(test)]
#[path = "../tests/unit/desk.rs"]
mod tests;
