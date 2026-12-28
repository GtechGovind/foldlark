//! Files on their way from the phone to this PC.

use std::{
    io::Read,
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use plugin_api::sharing::Kind;
use serde::Deserialize;
use serde_json::json;

use super::{give::CHUNK, http::Talk};
use crate::{
    desk::{Desk, Incoming, Offered, Tell},
    files::{Code, Unfinished},
};

const LARGEST_LIST: u64 = 1024 * 1024;
/// The user has this long to answer.
pub const ANSWER_LIMIT: Duration = Duration::from_secs(120);
/// The phone has this long to start the next file.
const PAUSE_LIMIT: Duration = Duration::from_secs(30);

pub struct Take<'a> {
    desk: &'a Desk,
    tell: Tell<'a>,
    into: PathBuf,
    code: &'a str,
    now: Mutex<Now<'a>>,
}

struct Now<'a> {
    offer: Option<Offer<'a>>,
    /// How the last offer ended, for the phone.
    ended: &'static str,
}

struct Offer<'a> {
    request: Incoming<'a>,
    /// Which files have come or are coming.
    begun: Vec<bool>,
    running: usize,
    accepted: bool,
    last: Instant,
}

#[derive(Deserialize)]
struct Listed {
    name: String,
    size: u64,
}

impl<'a> Now<'a> {
    /// The offer that a file belongs to, while it goes on.
    fn offer(&mut self, id: u64) -> Result<&mut Offer<'a>, Code> {
        let offer = self.offer.as_mut().filter(|offer| offer.request.id() == id && !offer.request.is_stopped());
        offer.ok_or("cancelled")
    }
}

impl<'a> Take<'a> {
    pub fn new(desk: &'a Desk, tell: Tell<'a>, into: PathBuf, code: &'a str) -> Self {
        Self { desk, tell, into, code, now: Mutex::new(Now { offer: None, ended: "none" }) }
    }

    /// The phone says what it wants to send.
    pub fn offer(&self, mut talk: Talk, from: (&str, Kind)) {
        let list = talk.body(LARGEST_LIST).and_then(|body| serde_json::from_slice::<Vec<Listed>>(&body).ok());
        let Some(list) = list else { return talk.answer("400 Bad Request", "", b"") };
        let mut now = self.lock();
        if now.offer.is_some() {
            drop(now);
            return talk.answer("409 Conflict", "", b"");
        }
        let files: Vec<_> = list.into_iter().map(|file| Offered { name: file.name, size: file.size }).collect();
        let begun = vec![false; files.len()];
        match Incoming::ask(self.desk, self.tell, &self.into, (from.0, from.1, self.code), files) {
            Ok(request) => {
                now.offer = Some(Offer { request, begun, running: 0, accepted: false, last: Instant::now() })
            }
            Err(code) => now.ended = code,
        }
        drop(now);
        self.state(talk);
    }

    /// The phone asks how it stands.
    pub fn state(&self, talk: Talk) {
        let now = self.lock();
        let state = match now.offer.as_ref().map(|offer| offer.request.answer()) {
            Some(None) => "waiting",
            Some(Some(true)) => "yes",
            Some(Some(false)) => "refused",
            None => now.ended,
        };
        drop(now);
        talk.json(&json!({ "state": state }));
    }

    /// The phone does not want to any more.
    pub fn cancel(&self, talk: Talk) {
        self.end(None, "cancelled_there");
        self.state(talk);
    }

    /// The phone sends one file.
    pub fn put(&self, mut talk: Talk, number: usize) {
        let Some((id, file)) = self.begin(number, talk.head.length) else {
            return talk.answer("409 Conflict", "", b"");
        };
        let result = file.and_then(|mut file| {
            let mut buffer = vec![0; CHUNK];
            while file.left() > 0 {
                let got = talk.read(&mut buffer).map_err(|_| "connection_lost")?;
                file.write(&buffer[..got])?;
                self.lock().offer(id)?.request.moved(got);
            }
            let mut now = self.lock();
            let offer = now.offer(id)?;
            (offer.running, offer.last) = (offer.running - 1, Instant::now());
            if offer.request.keep(file)? {
                (now.offer, now.ended) = (None, "done");
            }
            Ok(())
        });
        if let Err(code) = result {
            self.end(Some(id), code);
        }
        self.state(talk);
    }

    /// `None` when this file is not expected now.
    fn begin(&self, number: usize, size: Option<u64>) -> Option<(u64, Result<Unfinished, Code>)> {
        let mut now = self.lock();
        let offer = now.offer.as_mut().filter(|offer| !offer.request.is_stopped())?;
        if size? != offer.request.files().get(number)?.size || std::mem::replace(&mut offer.begun[number], true) {
            return None;
        }
        offer.running += 1;
        Some((offer.request.id(), offer.request.begin(number)))
    }

    /// `only` this offer. A file that breaks off late must not end the next one.
    fn end(&self, only: Option<u64>, code: Code) {
        let mut now = self.lock();
        if let Some(mut offer) = now.offer.take_if(|offer| only.is_none_or(|id| id == offer.request.id())) {
            offer.request.fail(code);
            now.ended = code;
        }
    }

    /// Call it often. Ends an offer that nobody answers or goes on with.
    pub fn tick(&self) {
        let mut now = self.lock();
        let Some(offer) = &mut now.offer else { return };
        let since = offer.last.elapsed();
        let code = match offer.request.answer() {
            Some(true) if !offer.accepted => {
                (offer.accepted, offer.last) = (true, Instant::now());
                return;
            }
            None if since >= ANSWER_LIMIT => "no_answer",
            Some(true) if offer.running == 0 && since >= PAUSE_LIMIT => "connection_lost",
            // The one who writes the file sees this too, but may be waiting for the phone.
            Some(false) if offer.accepted => "cancelled",
            Some(false) => "refused",
            _ => return,
        };
        let id = offer.request.id();
        drop(now);
        self.end(Some(id), code);
    }

    pub fn is_busy(&self) -> bool {
        self.lock().offer.is_some()
    }

    fn lock(&self) -> MutexGuard<'_, Now<'a>> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
