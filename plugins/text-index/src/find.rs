//! One search: a thread lists the files, several look into them, and each match goes to the app as it is found.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

use backend_core::{
    items::ItemKind,
    logs::{Job, events},
    search::{Find, Hit, Looked, MatchLine, TextDone, TextPart, Touched, Words, is_within, small_letter},
};
use backend_index::{Found, search_folder};
use backend_system::folders::list_folder;
use plugin_api::Reply;

use crate::{
    documents::{Documents, has_details, is_document},
    index::Index,
    look::{Look, Wanted},
    places::{as_found, look_at, now, seconds},
    read::{Buffers, read_text},
};

/// More than anyone reads.
const MOST: usize = 1000;
/// Matches are sent at least this often while there are any.
const SEND_EVERY: Duration = Duration::from_millis(50);
/// The app hears this often how far it is.
const TELL_EVERY: Duration = Duration::from_millis(500);
/// Files that wait for a free thread.
const WAITING: usize = 256;

/// A file whose name, kind, size and date fit.
pub struct Candidate {
    pub found: Found,
    /// What the index kept of a document, so it is not opened again.
    pub text: Option<String>,
}

/// What all threads of one search share. They end by themselves, so nobody waits for one that is stuck.
struct Search {
    ask: Find,
    words: Words,
    inside: Option<Wanted>,
    documents: Documents,
    data: PathBuf,
    is_stopped: AtomicBool,
    read: AtomicU64,
    skipped: AtomicU64,
}

/// Answers until everything was looked at, there is more than anyone reads, or the app cancels.
pub fn find(ask: Find, data: &Path, reply: &Reply) -> Result<TextDone, &'static str> {
    let job = Job::start(events::SEARCH_CONTENT);
    let done = start(ask, data).and_then(|search| search.answer(reply));
    match &done {
        Ok(Some((_, total))) => job.done(Some(*total as u64)),
        // Dropping it logs that it was cancelled.
        Ok(None) => drop(job),
        Err(code) => job.failed(code),
    }
    done?.map(|(done, _)| done).ok_or("stopped")
}

struct Started {
    search: Arc<Search>,
    hits: Receiver<Hit>,
    listed: Receiver<Result<(), &'static str>>,
}

fn start(ask: Find, data: &Path) -> Result<Started, &'static str> {
    let words = Words::parse(&ask.typed).filter(Words::needs_files).ok_or("nothing_to_find")?.on_clock(ask.clock);
    let inside = words.inside().filter(|inside| !inside.is_empty()).map(Wanted::new).transpose()?;
    if inside.is_none() && words.details().is_empty() {
        return Err("nothing_to_find");
    }
    let search = Arc::new(Search {
        ask,
        words,
        inside,
        documents: Documents::new(),
        data: data.into(),
        is_stopped: AtomicBool::new(false),
        read: AtomicU64::new(0),
        skipped: AtomicU64::new(0),
    });
    let (to_look, candidates) = sync_channel(WAITING);
    let (found, hits) = channel();
    let (say, listed) = channel();
    let lister = search.clone();
    let list = move || _ = say.send(lister.list(&to_look));
    thread::Builder::new().name("list".into()).spawn(list).map_err(|_| "no_thread")?;
    let candidates = Arc::new(Mutex::new(candidates));
    let count = thread::available_parallelism().map_or(2, |all| all.get().clamp(2, 8));
    for _ in 0..count {
        let (search, candidates, found) = (search.clone(), candidates.clone(), found.clone());
        let look = move || search.look(&candidates, &found);
        thread::Builder::new().name("look".into()).spawn(look).map_err(|_| "no_thread")?;
    }
    Ok(Started { search, hits, listed })
}

impl Started {
    /// Sends what is found, and at the end how many. `None` when the app cancelled.
    fn answer(self, reply: &Reply) -> Result<Option<(TextDone, usize)>, &'static str> {
        let mut batch = Vec::new();
        let (mut total, mut is_cut) = (0, false);
        let (mut sent, mut told) = (None::<Instant>, Instant::now());
        loop {
            let next = self.hits.recv_timeout(SEND_EVERY);
            let is_over = matches!(next, Err(RecvTimeoutError::Disconnected));
            batch.extend(next.ok());
            is_cut |= total + batch.len() >= MOST;
            let mut is_wanted = !reply.is_cancelled();
            if !batch.is_empty() && (is_over || is_cut || sent.is_none_or(|at| at.elapsed() >= SEND_EVERY)) {
                total += batch.len();
                is_wanted &= reply.part(&TextPart::Hits(std::mem::take(&mut batch)));
                sent = Some(Instant::now());
            }
            if told.elapsed() >= TELL_EVERY {
                is_wanted &= reply.part(&TextPart::Progress(self.looked()));
                told = Instant::now();
            }
            if !is_wanted || is_cut || is_over {
                self.search.is_stopped.store(true, Relaxed);
                if !is_wanted {
                    return Ok(None);
                }
                // All threads are done, so the answer of the one that lists is here.
                if is_over && let Ok(Err(code)) = self.listed.try_recv() {
                    return Err(code);
                }
                return Ok(Some((TextDone { looked: self.looked(), is_cut }, total)));
            }
        }
    }

    fn looked(&self) -> Looked {
        Looked { read: self.search.read.load(Relaxed), skipped: self.search.skipped.load(Relaxed) }
    }
}

impl Search {
    /// The index first, because it answers at once. Then the files it does not know.
    fn list(&self, to_look: &SyncSender<Candidate>) -> Result<(), &'static str> {
        let now = now();
        let is_stopped = || self.is_stopped.load(Relaxed);
        let mut seen = HashSet::new();
        let ask = &self.ask;
        let mut known = ask.known.as_slice();
        let asked = self.words.inside().filter(|_| ask.index && self.words.details().is_empty());
        let index = asked.and_then(|inside| Some((Index::open_to_read(&self.data)?, inside)));
        let answered = index.and_then(|(index, inside)| {
            index.candidates(inside, &mut |folder, item, text| {
                let is_here = ask.places.iter().any(|place| self.is_in_place(folder, place));
                if is_here && let Some(found) = as_found(folder, item, &self.words, now) {
                    seen.insert(found.path.clone());
                    return !is_stopped() && to_look.send(Candidate { found, text }).is_ok();
                }
                !is_stopped()
            })
        });
        if answered.is_none() {
            // Too short a word, a pattern, or no index: then the files themselves are read.
            known = &[];
        }
        let offer = |found: Found| {
            // An odd name cannot be told to the app.
            if found.path.to_str().is_some() && !is_stopped() {
                // Nobody listens any more when it was stopped.
                let _ = to_look.send(Candidate { found, text: None });
            }
        };
        let is_known = |path: &Path| known.iter().any(|folder| is_within(path, folder));
        for Touched { path, moved } in ask.changed.iter().filter(|touched| is_known(&touched.path)) {
            let Some(folder) = path.parent() else { continue };
            let mut new = |found: Found| {
                let folder = found.path.parent().unwrap_or(folder);
                let is_file = found.item.kind == ItemKind::File;
                let is_here = ask.places.iter().any(|place| self.is_in_place(folder, place));
                if is_file && is_here && seen.insert(found.path.clone()) {
                    offer(found);
                }
            };
            if let Some(item) = look_at(path) {
                as_found(folder, item, &self.words, now).into_iter().for_each(&mut new);
            } else if *moved {
                // A folder that came with all its files. One that is gone gives nothing.
                let _ =
                    search_folder(path, &self.words, &is_stopped, &mut |batch| batch.into_iter().for_each(&mut new));
            }
        }
        let mut result = Ok(());
        for (at, place) in ask.places.iter().enumerate() {
            if is_stopped() || is_known(place) {
                continue;
            }
            let earlier = &ask.places[..at];
            let is_done = |path: &Path| is_known(path) || ask.below && earlier.iter().any(|old| is_within(path, old));
            let mut add = |batch: Vec<Found>| {
                let files = batch.into_iter().filter(|found| found.item.kind == ItemKind::File);
                files.filter(|found| !is_done(&found.path)).for_each(offer);
            };
            let listed = if ask.below {
                search_folder(place, &self.words, &is_stopped, &mut add).map(drop).map_err(|error| error.code())
            } else {
                let mut give = |items: Vec<_>| {
                    add(items.into_iter().filter_map(|item| as_found(place, item, &self.words, now)).collect())
                };
                list_folder(place, &is_stopped, &mut give).map(drop).map_err(|error| error.code())
            };
            // Of several places, one that cannot be read must not hide the others.
            if ask.places.len() == 1 {
                result = listed;
            }
        }
        result
    }

    fn is_in_place(&self, folder: &Path, place: &Path) -> bool {
        is_within(folder, place) && (self.ask.below || is_within(place, folder))
    }

    /// Looks into one file after the other until there are no more.
    fn look(&self, candidates: &Mutex<Receiver<Candidate>>, found: &Sender<Hit>) {
        let mut buffers = Buffers::default();
        while !self.is_stopped.load(Relaxed) {
            let next = candidates.lock().unwrap_or_else(PoisonError::into_inner).recv();
            let Ok(Candidate { found: file, text }) = next else { return };
            let count = match self.look_into(&file, text, &mut buffers) {
                Some(line) => {
                    if let Some(line) = line {
                        let Found { path, item, rank } = file;
                        let modified = seconds(item.modified);
                        let hit = Hit {
                            path,
                            size: item.size,
                            modified,
                            hidden: item.hidden,
                            system: item.system,
                            rank,
                            line,
                        };
                        // Nobody listens any more when it was stopped.
                        let _ = found.send(hit);
                    }
                    &self.read
                }
                None => &self.skipped,
            };
            count.fetch_add(1, Relaxed);
        }
    }

    /// The line to show, `Some(None)` when it is not in there, and `None` when the file was passed over.
    fn look_into(&self, file: &Found, text: Option<String>, buffers: &mut Buffers) -> Option<Option<MatchLine>> {
        let is_stopped = || self.is_stopped.load(Relaxed);
        if file.item.cloud_only {
            return None;
        }
        let mut line = MatchLine::default();
        if !self.words.details().is_empty() {
            if !has_details(&file.item.name) {
                return Some(None);
            }
            let Some(own) = self.fitting_details(&file.path)? else { return Some(None) };
            line.text = own;
        }
        let Some(wanted) = &self.inside else { return Some(Some(line)) };
        let is_text_of_document = text.is_some() || is_document(&file.item.name);
        if is_text_of_document {
            let text = text.or_else(|| self.documents.text(&file.path, &is_stopped))?;
            // Documents have pages, not lines.
            return Some(wanted.find(text.as_bytes()).map(|line| MatchLine { number: None, ..line }));
        }
        let mut look = Look::new(wanted);
        read_text(&file.path, buffers, &mut |lines| look.feed(lines) || is_stopped()).ok()?;
        Some(look.finish())
    }

    /// The details that were asked for, or `Some(None)` when one does not fit.
    fn fitting_details(&self, path: &Path) -> Option<Option<String>> {
        let small = |text: &str| text.chars().map(small_letter).collect::<String>();
        let own = self.documents.details(path, &|| self.is_stopped.load(Relaxed))?;
        let mut fitting = Vec::new();
        for (wanted, value) in self.words.details() {
            let value = small(value);
            let Some((_, text)) = own.iter().find(|(detail, text)| detail == wanted && small(text).contains(&value))
            else {
                return Some(None);
            };
            fitting.push(text.as_str());
        }
        Some(Some(fitting.join(", ").chars().filter(|letter| !letter.is_control()).take(200).collect()))
    }
}
