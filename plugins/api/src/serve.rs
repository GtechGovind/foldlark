//! The plugin's side: reads questions, answers each on its own thread, and closes when nobody asks.

use std::{
    collections::HashMap,
    io::{self, Stdout},
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    thread,
    time::Duration,
};

use backend_core::logs;
use serde::{Serialize, de::DeserializeOwned};

use crate::{FromPlugin, ToPlugin, VERSION, Wish, read_message, write_message};

/// A plugin nobody asks anything closes after this time.
const IDLE_LIMIT: Duration = Duration::from_secs(60);

/// How often resting work looks whether it may go on.
const LOOK: Duration = Duration::from_millis(50);

/// Where one answer goes.
pub struct Reply {
    id: u64,
    out: Arc<Mutex<Stdout>>,
    wishes: Arc<Wishes>,
}

/// What the app said about one question since it asked.
#[derive(Default)]
struct Wishes {
    cancelled: AtomicBool,
    rests: AtomicBool,
}

impl Reply {
    /// Sends some of the answer. False when nobody wants the rest, so the work can stop.
    pub fn part(&self, body: &impl Serialize) -> bool {
        let sent =
            serde_json::to_value(body).is_ok_and(|body| self.send(&FromPlugin::Part { id: self.id, body }).is_ok());
        sent && !self.is_cancelled()
    }

    /// Ask this between small steps.
    pub fn is_cancelled(&self) -> bool {
        self.wishes.cancelled.load(Ordering::Relaxed)
    }

    /// What the app wants now. Long work asks this between small steps.
    pub fn wish(&self) -> Wish {
        if self.is_cancelled() {
            Wish::Stop
        } else if self.wishes.rests.load(Ordering::Relaxed) {
            Wish::Rest
        } else {
            Wish::GoOn
        }
    }

    /// Waits as long as the app wants the work to stand still. False when nobody wants the rest of it.
    pub fn may_go_on(&self) -> bool {
        while self.wish() == Wish::Rest {
            thread::sleep(LOOK);
        }
        !self.is_cancelled()
    }

    fn send(&self, message: &FromPlugin) -> io::Result<()> {
        send(&self.out, message)
    }
}

enum Event {
    Message(ToPlugin),
    Answered(u64),
    AppGone,
}

/// Answers the app until it is gone, or nobody asked for a minute. This is all the `main` of a plugin calls.
///
/// `answer` gives the last part of the answer, or a short fixed code of what went wrong. Nothing else in the
/// plugin may print to the standard output.
pub fn serve<Q, A>(
    program: &str,
    answer: impl Fn(Q, &Reply) -> Result<A, &'static str> + Send + Sync + 'static,
) -> io::Result<()>
where
    Q: DeserializeOwned,
    A: Serialize,
{
    serve_as(VERSION, program, answer)
}

/// Like [`serve`], in another version of the messages, such as that of the add-ons.
pub fn serve_as<Q, A>(
    version: u32,
    program: &str,
    answer: impl Fn(Q, &Reply) -> Result<A, &'static str> + Send + Sync + 'static,
) -> io::Result<()>
where
    Q: DeserializeOwned,
    A: Serialize,
{
    if let Some(data) = std::env::args_os().nth(1).filter(|data| !data.is_empty()) {
        let data = PathBuf::from(data);
        logs::ledger::keep(&data, program);
        // Without a place for logs it works all the same.
        let _ = logs::start_logging(&data.join("logs"), program);
    }
    let out = Arc::new(Mutex::new(io::stdout()));
    send(&out, &FromPlugin::Hello { version })?;
    let (events, happened) = channel();
    let read_events = events.clone();
    thread::Builder::new().name("questions".into()).spawn(move || read(&read_events))?;

    let answer = Arc::new(answer);
    let mut open = HashMap::new();
    loop {
        match happened.recv_timeout(IDLE_LIMIT) {
            Ok(Event::Message(ToPlugin::Ask { id, body })) => {
                let wishes = Arc::new(Wishes::default());
                open.insert(id, wishes.clone());
                let (reply, events, answer) = (Reply { id, out: out.clone(), wishes }, events.clone(), answer.clone());
                thread::Builder::new().name("answer".into()).spawn(move || {
                    let result = serde_json::from_value(body)
                        .map_err(|_| "unknown_request")
                        .and_then(|question| answer(question, &reply))
                        .and_then(|body| serde_json::to_value(body).map_err(|_| "bad_answer"));
                    let last = match result {
                        Ok(body) => FromPlugin::Done { id, body },
                        Err(code) => FromPlugin::Failed { id, code: code.into() },
                    };
                    if reply.send(&last).is_err_and(|error| error.kind() == io::ErrorKind::FileTooLarge) {
                        let _ = reply.send(&FromPlugin::Failed { id, code: "too_big".into() });
                    }
                    let _ = events.send(Event::Answered(id));
                })?;
            }
            Ok(Event::Message(ToPlugin::Cancel { id })) => {
                if let Some(wishes) = open.get(&id) {
                    wishes.cancelled.store(true, Ordering::Relaxed);
                }
            }
            Ok(Event::Message(ToPlugin::Rest { id, rests })) => {
                if let Some(wishes) = open.get(&id) {
                    wishes.rests.store(rests, Ordering::Relaxed);
                }
            }
            Ok(Event::Answered(id)) => _ = open.remove(&id),
            Err(RecvTimeoutError::Timeout) if open.is_empty() => {
                send(&out, &FromPlugin::Bye)?;
                break;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Event::AppGone) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    logs::flush(Duration::from_millis(200));
    Ok(())
}

fn read(events: &Sender<Event>) {
    let mut input = io::stdin().lock();
    while let Ok(message) = read_message(&mut input) {
        if events.send(Event::Message(message)).is_err() {
            return;
        }
    }
    let _ = events.send(Event::AppGone);
}

fn send(out: &Mutex<Stdout>, message: &FromPlugin) -> io::Result<()> {
    write_message(&mut *out.lock().unwrap_or_else(PoisonError::into_inner), message)
}
