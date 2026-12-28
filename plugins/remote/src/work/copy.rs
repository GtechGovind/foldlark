//! Copies a file or a folder with everything inside. A file gets its name only when all of it is there, and one that
//! was cut off goes on where it ended.

use std::{
    io::{self, Read},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};

use backend_core::items::ItemKind;
use backend_system::security::hash::{Kind, hash, hex};
use plugin_api::remote::Entry;

use super::{Item, Job, Place, pipe};
use crate::{
    here, pool,
    session::{CANCELLED, EXISTS, FAILED, GONE, Problem, Sending},
    time::seconds_of,
};

/// Files at the same time. Many small files are slow because of the way to the server and back.
const TOGETHER: usize = 3;
/// Waits before another try when the connection was lost.
const WAITS: [Duration; 4] =
    [Duration::from_secs(1), Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];

pub struct Copy<'j, 'a> {
    pub job: &'j Job<'a>,
    pub from: Place<'a>,
    pub to: Place<'a>,
    pub replace: bool,
    pub moving: bool,
}

impl Copy<'_, '_> {
    /// `items` is what `walk` gave. One that fails does not stop the others, and the first problem is told.
    pub fn run(&self, items: &[Item]) -> Result<(), Problem> {
        let Some(top) = items.first() else { return Err(FAILED) };
        self.check_places()?;
        if self.moving && top.entry.is_link && top.entry.kind == ItemKind::Folder {
            return Err("link_left_out");
        }
        if top.entry.kind == ItemKind::File {
            self.file(top, true)?;
            return if self.moving { self.from.remove(ItemKind::File, self.job.stop) } else { Ok(()) };
        }
        let first = Mutex::new(None);
        let failed = |item: &Item, problem| {
            let mut first = first.lock().unwrap_or_else(PoisonError::into_inner);
            if first.is_none() {
                *first = Some(problem);
            }
            // Counted all the same, so that the progress has an end.
            self.job.report.add(1, if item.entry.kind == ItemKind::File { item.entry.size } else { 0 });
        };
        // Folders first. Without the top one there is no place for anything.
        self.folder(top)?;
        let mut files = Vec::new();
        for item in &items[1..] {
            self.job.stop.check()?;
            if item.is_link_to_folder() {
                failed(item, "link_left_out");
            } else if item.entry.kind == ItemKind::File {
                files.push(item);
            } else if let Err(problem) = self.folder(item) {
                failed(item, problem);
            }
        }
        let next = AtomicUsize::new(0);
        let work = || {
            while let Some(item) = files.get(next.fetch_add(1, Relaxed)) {
                let done = self.job.stop.check().and_then(|()| self.file(item, false)).and_then(|()| {
                    // Only what has arrived goes away, one by one.
                    if self.moving {
                        self.from.inside(&item.path).remove(ItemKind::File, self.job.stop)
                    } else {
                        Ok(())
                    }
                });
                match done {
                    Err(CANCELLED) => return,
                    Err(problem) => failed(item, problem),
                    Ok(()) => {}
                }
            }
        };
        thread::scope(|scope| {
            for _ in 1..TOGETHER.min(files.len()) {
                // Without another thread it only takes longer.
                let _ = thread::Builder::new().name("copy".into()).spawn_scoped(scope, work);
            }
            work();
        });
        self.job.stop.check()?;
        if let Some(problem) = first.into_inner().unwrap_or_else(PoisonError::into_inner) {
            return Err(problem);
        }
        if self.moving {
            // One that is not empty has something new inside and stays.
            for folder in items.iter().rev().filter(|item| item.entry.kind == ItemKind::Folder) {
                self.from.inside(&folder.path).remove(ItemKind::Folder, self.job.stop)?;
            }
        }
        Ok(())
    }

    fn check_places(&self) -> Result<(), Problem> {
        self.to.check()?;
        if let (Place::There(server, from), Place::There(other, to)) = (&self.from, &self.to)
            && server == other
            && (from == to || from.is_empty() || to.strip_prefix(&**from).is_some_and(|rest| rest.starts_with('/')))
        {
            return Err("into_itself");
        }
        Ok(())
    }

    fn folder(&self, item: &Item) -> Result<(), Problem> {
        let to = self.to.inside(&item.path);
        to.check()?;
        to.new_folder(self.job.stop)?;
        self.job.report.add(1, 0);
        Ok(())
    }

    fn file(&self, item: &Item, is_alone: bool) -> Result<(), Problem> {
        let stop = self.job.stop;
        let (from, to) = (self.from.inside(&item.path), self.to.inside(&item.path));
        to.check()?;
        // In a folder that was just made, nothing can be there. A part of this file can only be beside one that
        // is copied alone.
        if is_alone && !self.replace && to.look(stop)?.is_some() {
            return Err(EXISTS);
        }
        let file = OneFile { copy: self, item: &item.entry, part: part_name(&from, &item.entry, &to)?, from, to };
        let mut known = if is_alone { None } else { Some(0) };
        let mut tries = WAITS.iter();
        loop {
            let counted = AtomicU64::new(0);
            let result = file.send(known, &counted);
            let problem = match result {
                Ok(()) => {
                    self.job.report.add(1, 0);
                    return Ok(());
                }
                Err(problem) => problem,
            };
            self.job.report.take_back(counted.load(Relaxed));
            if stop.is_set() {
                file.clean_up();
                return Err(CANCELLED);
            }
            match (problem, tries.next()) {
                // The other end is lost, but not this file: what is there already is used.
                (GONE, Some(wait)) => {
                    if stop.sleep(*wait).is_err() {
                        file.clean_up();
                        return Err(CANCELLED);
                    }
                    known = None;
                }
                // The part stays, so that the next copy of this file goes on.
                (GONE, None) => return Err(GONE),
                ("cannot_go_on", Some(_)) => known = Some(0),
                _ => {
                    file.clean_up();
                    return Err(problem);
                }
            }
        }
    }
}

struct OneFile<'c, 'a> {
    copy: &'c Copy<'c, 'a>,
    item: &'c Entry,
    from: Place<'a>,
    to: Place<'a>,
    part: Place<'a>,
}

impl OneFile<'_, '_> {
    /// `known` says how much of the file is there already, if anybody knows.
    fn send(&self, known: Option<u64>, counted: &AtomicU64) -> Result<(), Problem> {
        let (stop, size) = (self.copy.job.stop, self.item.size);
        match &self.to {
            Place::Here(to) => {
                let Place::Here(part) = &self.part else { return Err(FAILED) };
                let there = known.map_or_else(|| here::look(part).map(|part| part.map_or(0, |part| part.size)), Ok)?;
                let start = if there > size { 0 } else { there };
                self.read(start, counted, &mut |input| here::write(part, start, input))?;
                if here::look(part)?.is_none_or(|part| part.size != size) {
                    return Err("changed_meanwhile");
                }
                here::finish(part, to, self.item.modified, self.copy.replace)
            }
            Place::There(server, to) => {
                let Place::There(_, part) = &self.part else { return Err(FAILED) };
                let sending = pool::with(server, stop, |session| Ok(session.sending()))?;
                let start = match (sending, known) {
                    (Sending::GoesOn { unsure }, None) => {
                        let there = pool::with(server, stop, |session| session.look(part))?;
                        there.map_or(0, |part| if part.size > size { 0 } else { part.size.saturating_sub(unsure) })
                    }
                    _ => 0,
                };
                let target = if sending == Sending::Whole { to } else { part };
                self.read(start, counted, &mut |input| {
                    pool::with(server, stop, |session| session.write(target, start, size, input))
                })?;
                if sending == Sending::Whole {
                    return Ok(());
                }
                pool::with(server, stop, |session| {
                    if start > 0 && session.look(part)?.is_none_or(|part| part.size != size) {
                        return Err("changed_meanwhile");
                    }
                    if let Some(modified) = self.item.modified {
                        session.set_modified(part, seconds_of(modified));
                    }
                    session.rename(part, to, ItemKind::File, self.copy.replace)
                })
            }
        }
    }

    fn read(
        &self,
        start: u64,
        counted: &AtomicU64,
        work: &mut dyn FnMut(&mut dyn Read) -> Result<(), Problem>,
    ) -> Result<(), Problem> {
        let job = self.copy.job;
        let count = |bytes: u64| {
            counted.fetch_add(bytes, Relaxed);
            job.report.add(0, bytes);
        };
        count(start);
        let mut work = |input: &mut dyn Read| {
            // One byte more than expected shows that the file grew, and then it is another file.
            let mut input = Counting { input: input.take(self.item.size - start + 1), count: &count, copy: self.copy };
            work(&mut input)?;
            if counted.load(Relaxed) == self.item.size { Ok(()) } else { Err("changed_meanwhile") }
        };
        match &self.from {
            Place::Here(path) => work(&mut here::open(path, start)?),
            Place::There(server, path) => pipe::read_from(server, path, start, job.stop, work),
        }
    }

    /// Takes away what is there of a file that nobody will finish.
    fn clean_up(&self) {
        // The user has stopped the rest, but this must still be done, and not for long.
        let stop = crate::stop::Stop::default();
        match &self.part {
            Place::Here(path) => _ = here::remove(path, ItemKind::File),
            Place::There(server, part) => {
                let Place::There(_, to) = &self.to else { return };
                let _ = thread::scope(|scope| {
                    let clean = || {
                        pool::with(server, &stop, |session| {
                            if session.sending() == Sending::Whole {
                                session.forget_pieces(to);
                                Ok(())
                            } else {
                                session.remove(part, ItemKind::File)
                            }
                        })
                    };
                    let done = scope.spawn(clean);
                    for _ in 0..75 {
                        if done.is_finished() {
                            break;
                        }
                        thread::sleep(Duration::from_millis(20));
                    }
                    stop.set();
                    done.join()
                });
            }
        }
    }
}

struct Counting<'c, 'a, R> {
    input: R,
    count: &'c dyn Fn(u64),
    copy: &'c Copy<'c, 'a>,
}

impl<R: Read> Read for Counting<'_, '_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.copy.job.stop.check().map_err(|problem| io::Error::other(here::Inner(problem)))?;
        let size = self.input.read(buffer)?;
        (self.count)(size as u64);
        Ok(size)
    }
}

/// The same for the same file, so that another try finds it, and another one after the file was changed.
fn part_name<'a>(from: &Place, item: &Entry, to: &Place<'a>) -> Result<Place<'a>, Problem> {
    let source = match from {
        Place::Here(path) => path.to_string_lossy().into_owned(),
        Place::There(server, path) => format!("{}/{path}", server.secret()),
    };
    let target = match to {
        Place::Here(path) => path.to_string_lossy().into_owned(),
        Place::There(_, path) => path.clone(),
    };
    let text = format!("{source}\n{target}\n{}\n{:?}", item.size, item.modified);
    let sum = hash(Kind::Sha256, text.as_bytes()).map_err(|_| FAILED)?;
    Ok(to.beside(&format!(".foldlark-{}.part", hex(&sum[..8]))))
}
