//! Files on their way from this PC to the phone.

use std::{
    io::Read,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use plugin_api::sharing::{Nearby, Step};
use serde_json::{Value, json};

use super::http::{SILENCE, Talk, part, save_as};
use crate::{
    desk::{BETWEEN, Tell},
    files::Outgoing,
};

pub const CHUNK: usize = 256 * 1024;
/// A browser that lost the connection often goes on by itself. We wait this long before we call it lost.
const COMES_BACK: Duration = Duration::from_secs(5);
/// The phone may want a file again after it has all of them.
const AFTER: Duration = Duration::from_secs(60);

pub struct Give<'a> {
    files: Vec<Outgoing>,
    /// The last file is a zip with all others in it.
    has_all: bool,
    tell: Tell<'a>,
    way: Mutex<Way>,
}

struct Way {
    /// Which bytes of each file have left.
    sent: Vec<Spans>,
    /// When the last download started, moved or ended.
    last: Instant,
    told: Instant,
    /// The last download broke off and none has started since.
    broken: bool,
    all_sent: bool,
}

impl<'a> Give<'a> {
    pub fn new(files: Vec<Outgoing>, all: Option<Outgoing>, tell: Tell<'a>) -> Self {
        let has_all = all.is_some();
        let files: Vec<_> = files.into_iter().chain(all).collect();
        let now = Instant::now();
        let sent = files.iter().map(|_| Spans::default()).collect();
        let way = Way { sent, last: now, told: now, broken: false, all_sent: false };
        Self { files, has_all, tell, way: Mutex::new(way) }
    }

    /// What the page shows.
    pub fn list(&self) -> Value {
        let files = self.files.iter().map(|file| json!({ "name": file.name, "size": file.size }));
        let mut files: Vec<_> = files.collect();
        let all = if self.has_all { files.pop() } else { None };
        json!({ "files": files, "all": all })
    }

    /// Sends one file, or the part of it that the browser asks for.
    pub fn send(&self, mut talk: Talk, number: usize) {
        let Some(file) = self.files.get(number) else { return talk.answer("404 Not Found", "", b"") };
        let name = format!(
            "{}Content-Type: application/octet-stream\r\nETag: \"{number}-{}\"\r\n",
            save_as(&file.name),
            file.size
        );
        let whole = || file.open().map(|reader| ("200 OK", String::new(), 0, file.size, reader));
        let opened = match part(talk.head.range.as_deref(), file.size) {
            Ok(Some((start, count))) => match file.open_at(start) {
                Some(reader) => reader.map(|reader| {
                    let place = format!("Content-Range: bytes {start}-{}/{}\r\n", start + count - 1, file.size);
                    ("206 Partial Content", place, start, count, reader)
                }),
                None => whole(),
            },
            Ok(None) => whole(),
            Err(()) => {
                let size = format!("Content-Range: bytes */{}\r\n", file.size);
                return talk.answer("416 Range Not Satisfiable", &size, b"");
            }
        };
        // It was there when the page opened.
        let Ok((status, place, start, count, reader)) = opened else { return talk.answer("404 Not Found", "", b"") };
        let ranges = if file.can_start_anywhere() { "Accept-Ranges: bytes\r\n" } else { "" };
        if talk.start(status, &format!("{name}{ranges}{place}"), count).is_err() {
            return;
        }
        if talk.head.method == "HEAD" {
            talk.finish(SILENCE);
            return;
        }
        {
            let mut way = self.lock();
            way.sent[number].running += 1;
            way.broken = false;
        }
        let (last, whole) = self.pour(&mut talk, reader.take(count), number, start);
        let arrived = whole && talk.finish(SILENCE);
        let mut way = self.lock();
        let sent = &mut way.sent[number];
        sent.running -= 1;
        // A browser that loads a file in parts gives up the first connection where the next one goes on.
        if arrived || sent.running > 0 {
            sent.add(last);
        } else {
            way.broken = true;
        }
        way.last = Instant::now();
        drop(way);
        self.report(true);
    }

    /// Also gives the last piece. Nobody knows yet whether that one arrived.
    fn pour(&self, talk: &mut Talk, mut reader: impl Read, number: usize, start: u64) -> ((u64, u64), bool) {
        let (mut buffer, mut last) = (vec![0; CHUNK], (start, start));
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => return (last, true),
                Ok(got) if talk.write(&buffer[..got]).is_ok() => {
                    let mut way = self.lock();
                    way.sent[number].add(last);
                    way.last = Instant::now();
                    drop(way);
                    last = (last.1, last.1 + got as u64);
                    self.report(false);
                }
                _ => return (last, false),
            }
        }
    }

    /// Tells the app how far it is.
    fn report(&self, now: bool) {
        let mut way = self.lock();
        if way.all_sent || !now && way.told.elapsed() < BETWEEN {
            return;
        }
        way.told = Instant::now();
        let singles = self.files.len() - usize::from(self.has_all);
        let is_whole = |at: usize| way.sent[at].count() == self.files[at].size && way.sent[at].touched;
        let sum = |files: std::ops::Range<usize>| Step::Moving {
            done: files.clone().map(|at| way.sent[at].count()).sum(),
            total: files.map(|at| self.files[at].size).sum(),
        };
        let zipped = self.has_all && way.sent[singles].touched;
        let step = if way.running() == 0 && (zipped && is_whole(singles) || (0..singles).all(is_whole)) {
            Step::Done { files: singles as u64, first: None }
        } else if zipped {
            sum(singles..singles + 1)
        } else {
            sum(0..singles)
        };
        if matches!(step, Step::Done { .. }) {
            way.all_sent = true;
        }
        drop(way);
        (self.tell)(Nearby::Giving(step));
    }

    /// Call it often. True when the page is no longer needed.
    pub fn tick(&self) -> bool {
        let mut way = self.lock();
        if way.running() > 0 {
            return false;
        }
        if way.broken && way.last.elapsed() >= COMES_BACK {
            way.broken = false;
            drop(way);
            (self.tell)(Nearby::Giving(Step::Failed("connection_lost".into())));
            return false;
        }
        way.all_sent && way.last.elapsed() >= AFTER
    }

    pub fn is_busy(&self) -> bool {
        self.lock().running() > 0
    }

    fn lock(&self) -> MutexGuard<'_, Way> {
        self.way.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Way {
    fn running(&self) -> usize {
        self.sent.iter().map(|file| file.running).sum()
    }
}

/// Parts of one file. Browsers load large files in several parts at the same time, and some parts twice.
#[derive(Default)]
struct Spans {
    parts: Vec<(u64, u64)>,
    /// An empty file is sent too.
    touched: bool,
    /// Connections that send this file now.
    running: usize,
}

impl Spans {
    fn add(&mut self, part: (u64, u64)) {
        self.touched = true;
        self.parts.push(part);
        self.parts.sort_unstable();
        self.parts.dedup_by(|next, part| {
            let joined = next.0 <= part.1;
            if joined {
                part.1 = part.1.max(next.1);
            }
            joined
        });
    }

    fn count(&self) -> u64 {
        self.parts.iter().map(|(start, end)| end - start).sum()
    }
}

#[cfg(test)]
#[path = "../../tests/unit/page/give.rs"]
mod tests;
