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
use plugin_api::sharing::{Known, Met, Step};

use super::{
    channel::{Channel, Event},
    handshake, known,
    name::Me,
    offline::{self, Chunk, Offline},
    seal::Side,
    sharing::{self, Item, Sharing},
    wire::Wire,
};
use crate::{
    crypto::random,
    desk::BETWEEN,
    files::{Code, Outgoing, Token, total},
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

/// A device that can be reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    /// As it says itself.
    pub name: String,
    pub address: SocketAddr,
    /// It has this app too.
    pub is_ours: bool,
    /// The known device that it says it is.
    pub known: Option<String>,
}

/// What goes to one device.
pub struct Order<'a> {
    pub to: &'a Peer,
    pub me: &'a Me,
    pub files: &'a [Outgoing],
    pub known: Option<&'a [Known]>,
    /// Makes the tokens of the files.
    pub key: Option<Vec<u8>>,
    pub stopped: &'a (dyn Fn() -> bool + Sync),
    /// Gets each step except for the end.
    pub tell: &'a dyn Fn(Step),
}

/// Ends when everything has arrived.
pub fn send(order: &Order) -> Result<(), Code> {
    let Order { to, me, stopped, .. } = *order;
    let line = ledger::connect(&to.address.ip().to_string(), Purpose::Sharing);
    let stream = TcpStream::connect_timeout(&to.address, CONNECT_LIMIT).map_err(|_| "not_reachable")?;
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
        let result = talk(&channel, order);
        if !matches!(result, Ok(()) | Err("can_go_on" | "connection_lost")) {
            // Otherwise the other side would keep a part for later.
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

/// Both sides say that they have no account in common. Nothing about files comes before that.
///
/// Two apps like this one also find out here whether they know each other. The one who sends says something about it
/// first, and only when the network showed that the other is such an app. Without `known` nothing is said.
pub fn greet(channel: &Channel, side: Side, known: Option<&[Known]>, stopped: &dyn Fn() -> bool) -> Result<Met, Code> {
    let proofs = |known| known::proofs(known, side, &channel.secrets);
    let first = known.filter(|_| side == Side::Client).map(proofs).transpose()?;
    channel.say(sharing::key_encryption(&random()?, first.as_deref()))?;
    let from_client = wait(channel, STEP_LIMIT, stopped, |message| match message {
        Sharing::KeyEncryption(proofs) => Some(proofs),
        _ => None,
    })?;
    let second = known.filter(|_| side == Side::Server && from_client.is_some()).map(proofs).transpose()?;
    channel.say(sharing::key_result(second.as_deref()))?;
    let from_server = wait(channel, STEP_LIMIT, stopped, |message| match message {
        Sharing::KeyResult(proofs) => Some(proofs),
        _ => None,
    })?;
    let (theirs, other) = if side == Side::Client { (from_server, Side::Server) } else { (from_client, Side::Client) };
    match (known, theirs) {
        (Some(known), Some(theirs)) => known::meet(known, &theirs, other, &channel.secrets),
        _ => Ok(Met::Stranger),
    }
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

fn talk(channel: &Channel, order: &Order) -> Result<(), Code> {
    let Order { to, files, stopped, tell, .. } = *order;
    let met = greet(channel, Side::Client, order.known.filter(|_| to.is_ours), stopped)?;
    if to.known.as_ref().is_some_and(|id| met != Met::Known(id.clone())) {
        // The user chose a device by its name in the list, and this is another one.
        return Err("handshake_failed");
    }
    // Somebody else who gets the same file sees other tokens, and so cannot ask that one about it.
    let whom = match &met {
        Met::Stranger => None,
        Met::New(_) => Some(to.name.clone()),
        Met::Known(id) => Some(id.clone()),
    };
    let token = |file: &Outgoing| file.token(order.key.as_ref()?, whom.as_ref()?);
    tell(Step::Waiting { code: channel.secrets.code.clone(), met });
    let start = u64::from_le_bytes(random()?) >> 2;
    let items = (start..).zip(files).map(|(payload, file)| Item {
        payload,
        name: file.name.clone(),
        size: file.size,
        is_file: true,
        token: token(file),
    });
    let items: Vec<_> = items.collect();
    channel.say(sharing::introduction(&items))?;
    let (answer, have) = wait(channel, ANSWER_LIMIT, stopped, |message| match message {
        Sharing::Response(answer, have) => Some((answer, have)),
        _ => None,
    })?;
    if let Some(code) = answer.code() {
        return Err(code);
    }
    let result = give(channel, order, &items, &have, &token);
    let can_go_on = result == Err("connection_lost") && items.iter().any(|item| item.token.is_some());
    if can_go_on { Err("can_go_on") } else { result }
}

/// Sends the files, each from where the other side `has` it already. `token` says whether one is still the same.
fn give(
    channel: &Channel,
    order: &Order,
    items: &[Item],
    has: &[u64],
    token: &dyn Fn(&Outgoing) -> Option<Token>,
) -> Result<(), Code> {
    let Order { files, stopped, tell, .. } = *order;
    let start = |number: usize| {
        let item = &items[number];
        has.get(number).copied().filter(|start| item.token.is_some() && *start <= item.size).unwrap_or(0)
    };
    let (mut done, all, mut told) = ((0..items.len()).map(start).sum(), total(files), Instant::now());
    tell(Step::Moving { done, total: all });
    let mut buffer = vec![0; CHUNK];
    for (number, (item, file)) in items.iter().zip(files).enumerate() {
        let mut offset = start(number);
        let mut reader = if offset == 0 { file.open()? } else { file.open_at(offset).ok_or("file_changed")?? };
        loop {
            let got = reader.read(&mut buffer).map_err(|_| "file_changed")?;
            if got == 0 && item.token.is_some() && token(file) != item.token {
                // The other side would have the start of the old one and the end of the new one.
                return Err("file_changed");
            }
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
