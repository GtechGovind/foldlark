//! Sends files to a phone or PC with Quick Share.
//!
//! Source for the order of the messages: google/nearby (Apache 2.0), sharing/outgoing_share_session.cc.

use std::{
    io::Read,
    net::{SocketAddr, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use backend_core::logs::ledger::{self, Purpose};
use plugin_api::sharing::Step;

use super::{
    channel::{Channel, Event},
    handshake,
    name::Me,
    offline::{self, Chunk, Offline},
    seal::Side,
    sharing::{self, Item, Sharing},
    wire::Wire,
};
use crate::{
    crypto::random,
    desk::BETWEEN,
    files::{Code, Outgoing, total},
    network::{door::Counted, hang_up},
};

const CONNECT_LIMIT: Duration = Duration::from_secs(10);
/// Every step before the files, except for the user of the phone.
const STEP_LIMIT: Duration = Duration::from_secs(15);
/// The phone itself gives up after a minute.
const ANSWER_LIMIT: Duration = Duration::from_secs(65);
/// How long the phone may take to store the last file.
const END_LIMIT: Duration = Duration::from_secs(60);
const LOOK: Duration = Duration::from_millis(50);
const CHUNK: usize = 512 * 1024;
const LARGEST_HELLO: usize = 64 * 1024;

/// Ends when everything has arrived. `tell` gets each step except for the end.
pub fn send(
    to: SocketAddr,
    me: &Me,
    files: &[Outgoing],
    stopped: &(dyn Fn() -> bool + Sync),
    tell: &dyn Fn(Step),
) -> Result<(), Code> {
    let line = ledger::connect(&to.ip().to_string(), Purpose::Sharing);
    let stream = TcpStream::connect_timeout(&to, CONNECT_LIMIT).map_err(|_| "not_reachable")?;
    let _ = stream.set_nodelay(true);
    let _counted = Counted::new(&stream, line.into());
    let copy = stream.try_clone().map_err(|_| "connection_lost")?;
    let finished = AtomicBool::new(false);
    thread::scope(|threads| {
        // Wakes us when the user stops it while we wait for the other side.
        threads.spawn(|| {
            let start = Instant::now();
            while !finished.load(Ordering::Relaxed) {
                if stopped() || start.elapsed() > STEP_LIMIT {
                    hang_up(&copy);
                }
                thread::sleep(LOOK);
            }
        });
        let channel = connect(Wire(stream), me);
        finished.store(true, Ordering::Relaxed);
        let channel = channel.map_err(|code| if stopped() { "cancelled" } else { code })?;
        let result = talk(&channel, files, stopped, tell);
        if result == Err("cancelled") {
            let _ = channel.say(sharing::cancel()).and_then(|()| channel.say_bye());
        }
        result
    })
}

/// Ends with a safe connection.
fn connect(mut wire: Wire, me: &Me) -> Result<Channel, Code> {
    wire.write(&offline::request(&me.id, &me.name, &me.description, u32::from_le_bytes(random()?) >> 1))?;
    let secrets = handshake::client(&mut wire)?;
    wire.write(&offline::response(true))?;
    if read_response(&mut wire)? { Channel::new(wire, secrets, Side::Client) } else { Err("refused") }
}

/// Whether the other side goes on with the connection.
pub fn read_response(wire: &mut Wire) -> Result<bool, Code> {
    loop {
        match Offline::read(&wire.read(LARGEST_HELLO)?).ok_or("damaged")? {
            Offline::Response(accept) => return Ok(accept),
            Offline::KeepAlive { .. } | Offline::Other => {}
            _ => return Err("damaged"),
        }
    }
}

/// Both sides say that they do not know each other. Nothing about files comes before that.
pub fn greet(channel: &Channel, stopped: &dyn Fn() -> bool) -> Result<(), Code> {
    let noise: [u8; 78] = random()?;
    channel.say(sharing::key_encryption(&noise))?;
    let answer = wait(channel, STEP_LIMIT, stopped, |message| matches!(message, Sharing::KeyEncryption).then_some(()));
    answer?;
    channel.say(sharing::key_result())?;
    wait(channel, STEP_LIMIT, stopped, |message| matches!(message, Sharing::KeyResult).then_some(()))
}

/// Waits for one message and skips others that do no harm.
pub fn wait<T>(
    channel: &Channel,
    limit: Duration,
    stopped: &dyn Fn() -> bool,
    is_it: impl Fn(Sharing) -> Option<T>,
) -> Result<T, Code> {
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if stopped() {
            return Err("cancelled");
        }
        match channel.next(LOOK)? {
            Some(Event::Note(_, note)) => match Sharing::read(&note).ok_or("damaged")? {
                Sharing::Cancel => return Err("cancelled_there"),
                message => {
                    if let Some(found) = is_it(message) {
                        return Ok(found);
                    }
                }
            },
            Some(Event::Bye | Event::GivenUp) => return Err("cancelled_there"),
            Some(Event::Chunk(_)) => return Err("damaged"),
            None => {}
        }
    }
    Err("no_answer")
}

fn talk(channel: &Channel, files: &[Outgoing], stopped: &dyn Fn() -> bool, tell: &dyn Fn(Step)) -> Result<(), Code> {
    tell(Step::Waiting { code: channel.code.clone() });
    greet(channel, stopped)?;
    let start = u64::from_le_bytes(random()?) >> 2;
    let items = (start..).zip(files).map(|(payload, file)| Item {
        payload,
        name: file.name.clone(),
        size: file.size,
        is_file: true,
    });
    let items: Vec<_> = items.collect();
    channel.say(sharing::introduction(&items))?;
    let answer = wait(channel, ANSWER_LIMIT, stopped, |message| match message {
        Sharing::Response(answer) => Some(answer),
        _ => None,
    })?;
    if let Some(code) = answer.code() {
        return Err(code);
    }

    let (mut done, all, mut told) = (0, total(files), Instant::now());
    tell(Step::Moving { done, total: all });
    let mut buffer = vec![0; CHUNK];
    for (item, file) in items.iter().zip(files) {
        let (mut reader, mut offset) = (file.open()?, 0);
        loop {
            let got = reader.read(&mut buffer).map_err(|_| "file_changed")?;
            let (payload, body) = (item.payload, buffer[..got].to_vec());
            channel.send(&Chunk { payload, is_file: true, total: item.size, offset, last: got == 0, body })?;
            if got == 0 {
                break;
            }
            (offset, done) = (offset + got as u64, done + got as u64);
            if told.elapsed() >= BETWEEN {
                told = Instant::now();
                tell(Step::Moving { done, total: all });
            }
            if stopped() {
                return Err("cancelled");
            }
            if is_ended(channel, Duration::ZERO)? {
                return Err("cancelled_there");
            }
        }
    }
    tell(Step::Moving { done: all, total: all });
    // The other side ends the connection when it has stored everything.
    let end = Instant::now() + END_LIMIT;
    while Instant::now() < end {
        if stopped() {
            return Err("cancelled");
        }
        if is_ended(channel, LOOK)? {
            return Ok(());
        }
    }
    Err("connection_lost")
}

/// Whether the other side has ended the connection. Fails when it stopped the files.
fn is_ended(channel: &Channel, wait: Duration) -> Result<bool, Code> {
    match channel.next(wait)? {
        Some(Event::Bye) => Ok(true),
        Some(Event::GivenUp) => Err("cancelled_there"),
        Some(Event::Note(_, note)) if Sharing::read(&note) == Some(Sharing::Cancel) => Err("cancelled_there"),
        _ => Ok(false),
    }
}
