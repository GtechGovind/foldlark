//! A safe connection to another device, and what comes in over it.

use std::{
    collections::HashMap,
    net::TcpStream,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Receiver, RecvTimeoutError, sync_channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use super::{
    handshake::Secrets,
    offline::{self, ALIVE_EACH, ALIVE_LIMIT, Chunk, Offline},
    seal::{Seal, Side},
    wire::Wire,
};
use crate::{crypto::random, files::Code, network::hang_up};

/// Larger than any message Google's own programs send.
const LARGEST: usize = 4 * 1024 * 1024;
/// A message about files. A text that is shared comes the same way.
const LARGEST_NOTE: u64 = 1024 * 1024;
/// So many notes can be open at the same time.
const MOST_NOTES: usize = 4;
/// Messages that wait for us. With more, the other side has to wait.
const WAITING: usize = 4;

pub enum Event {
    /// A whole small payload with its number: a message about files, or a text that is shared.
    Note(u64, Vec<u8>),
    /// A part of a file.
    Chunk(Chunk),
    /// The other side ended the connection as it should.
    Bye,
    /// The other side stopped a file.
    GivenUp,
}

pub struct Channel {
    stream: TcpStream,
    out: Arc<Mutex<Sender>>,
    events: Receiver<Result<Event, Code>>,
    reader: JoinHandle<()>,
    /// Both screens show it.
    pub code: String,
}

struct Sender {
    wire: Wire,
    seal: Seal,
    last: Instant,
    alive: u64,
}

impl Sender {
    fn send(&mut self, message: &[u8]) -> Result<(), Code> {
        self.last = Instant::now();
        let message = self.seal.close(message)?;
        self.wire.write(&message)
    }
}

impl Channel {
    pub fn new(wire: Wire, secrets: Secrets, side: Side) -> Result<Self, Code> {
        let lost = |_| "connection_lost";
        let other = if side == Side::Client { Side::Server } else { Side::Client };
        let (stream, reader) = (wire.0.try_clone().map_err(lost)?, Wire(wire.0.try_clone().map_err(lost)?));
        let limit = Some(Duration::from_millis(ALIVE_LIMIT));
        stream.set_read_timeout(limit).map_err(lost)?;
        stream.set_write_timeout(limit).map_err(lost)?;
        let seal = Seal::new(&secrets.next, side)?;
        let out = Arc::new(Mutex::new(Sender { wire, seal, last: Instant::now(), alive: 0 }));
        let (send, events) = sync_channel(WAITING);
        let mut reader = Reader { wire: reader, seal: Seal::new(&secrets.next, other)?, notes: HashMap::new() };
        let answers = out.clone();
        let read = move || {
            while let Some(event) = reader.next(&answers).transpose() {
                let ended = event.is_err() || matches!(event, Ok(Event::Bye));
                if send.send(event).is_err() || ended {
                    return;
                }
            }
        };
        let reader = thread::Builder::new().name("quick share".into()).spawn(read).map_err(lost)?;
        Ok(Self { stream, out, events, reader, code: secrets.code })
    }

    /// The next thing the other side does, or `None` when it does nothing for `wait`.
    pub fn next(&self, wait: Duration) -> Result<Option<Event>, Code> {
        self.stay_alive()?;
        match self.events.recv_timeout(wait) {
            Ok(event) => event.map(Some),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err("connection_lost"),
        }
    }

    /// Sends a message about files.
    pub fn say(&self, message: Vec<u8>) -> Result<(), Code> {
        let payload = u64::from_le_bytes(random()?) >> 1;
        let total = message.len() as u64;
        self.send(&Chunk { payload, is_file: false, total, offset: 0, last: false, body: message })?;
        self.send(&Chunk { payload, is_file: false, total, offset: total, last: true, body: Vec::new() })
    }

    pub fn send(&self, chunk: &Chunk) -> Result<(), Code> {
        lock(&self.out).send(&offline::chunk(chunk))
    }

    /// Says that we are done.
    pub fn say_bye(&self) -> Result<(), Code> {
        lock(&self.out).send(&offline::disconnection(false))
    }

    /// Shows the other side that we are still here.
    fn stay_alive(&self) -> Result<(), Code> {
        let mut out = lock(&self.out);
        if out.last.elapsed() < Duration::from_millis(ALIVE_EACH) {
            return Ok(());
        }
        out.alive += 1;
        let number = out.alive;
        out.send(&offline::keep_alive(false, number))
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        // A last message may still be on its way. The other side closes when it has it.
        let _ = self.stream.shutdown(std::net::Shutdown::Write);
        let end = Instant::now() + Duration::from_secs(1);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            if !matches!(self.events.recv_timeout(left), Ok(Ok(_))) {
                break;
            }
        }
        while !self.reader.is_finished() {
            hang_up(&self.stream);
            // It may also wait for room to tell us something.
            let _ = self.events.recv_timeout(Duration::from_millis(5));
        }
    }
}

struct Reader {
    wire: Wire,
    seal: Seal,
    /// Messages of which not everything has come.
    notes: HashMap<u64, Vec<u8>>,
}

impl Reader {
    /// The next event. Never `Ok(None)`: the type only makes the loop above simple.
    fn next(&mut self, answers: &Mutex<Sender>) -> Result<Option<Event>, Code> {
        loop {
            let message = self.wire.read(LARGEST)?;
            let message = self.seal.open(&message)?;
            match Offline::read(&message).ok_or("damaged")? {
                Offline::Chunk(chunk) if chunk.is_file => return Ok(Some(Event::Chunk(chunk))),
                Offline::Chunk(chunk) => {
                    if let Some(event) = self.note(chunk)? {
                        return Ok(Some(event));
                    }
                }
                Offline::GivenUp => return Ok(Some(Event::GivenUp)),
                Offline::KeepAlive { answer: false, number } => {
                    lock(answers).send(&offline::keep_alive(true, number))?;
                }
                Offline::Disconnection { wants_answer } => {
                    if wants_answer {
                        // It may be gone already.
                        let _ = lock(answers).send(&offline::disconnection(true));
                    }
                    return Ok(Some(Event::Bye));
                }
                _ => {}
            }
        }
    }

    /// Puts a message about files together.
    fn note(&mut self, chunk: Chunk) -> Result<Option<Event>, Code> {
        let Chunk { payload, total, offset, last, body, .. } = chunk;
        let is_new = !self.notes.contains_key(&payload);
        if total > LARGEST_NOTE || is_new && self.notes.len() >= MOST_NOTES {
            return Err("damaged");
        }
        let note = self.notes.entry(payload).or_default();
        if offset != note.len() as u64 || offset + body.len() as u64 > total {
            return Err("damaged");
        }
        note.extend(body);
        if !last {
            return Ok(None);
        }
        let note = self.notes.remove(&payload).filter(|note| note.len() as u64 == total).ok_or("damaged")?;
        Ok(Some(Event::Note(payload, note)))
    }
}

fn lock(out: &Mutex<Sender>) -> std::sync::MutexGuard<'_, Sender> {
    out.lock().unwrap_or_else(PoisonError::into_inner)
}
