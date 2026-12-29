//! Receives files from a phone or PC with Quick Share.
//!
//! Source for the order of the messages: google/nearby (Apache 2.0), sharing/incoming_share_session.cc.

use std::{
    collections::HashMap,
    net::{IpAddr, TcpListener, TcpStream},
    path::Path,
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use plugin_api::sharing::{Kind, Known, Met};

use super::{
    channel::{Channel, Event},
    handshake,
    name::describe,
    offline::{self, Offline},
    seal::Side,
    send::{greet, read_response, wait},
    sharing::{self, Answer, Item, Sharing},
    wire::Wire,
};
use crate::{
    desk::{Desk, From, Incoming, Offered, Tell},
    files::{Code, Unfinished},
    network::{door, hang_up},
};

const LOOK: Duration = Duration::from_millis(50);
/// From the first byte to the request that the user sees.
const HELLO_LIMIT: Duration = Duration::from_secs(30);
/// The phone itself gives up after a minute.
const ANSWER_LIMIT: Duration = Duration::from_secs(60);
/// How long nothing of a file may come, although the other side is still there.
const PAUSE_LIMIT: Duration = Duration::from_secs(60);
/// Connections at the same time, of one device and of all.
const MOST_EACH: usize = 2;
const MOST: usize = 8;
const LARGEST_HELLO: usize = 64 * 1024;

/// What this PC does with those who come.
pub struct Host<'a> {
    pub into: &'a Path,
    pub known: Option<&'a [Known]>,
    pub desk: &'a Desk,
    pub tell: Tell<'a>,
    /// Why everything has to end now.
    pub stopped: &'a (dyn Fn() -> Option<Code> + Sync),
}

struct Guest {
    from: IpAddr,
    stream: TcpStream,
    /// When it has to be done with the greeting. Then the user decides how long it takes.
    until: Option<Instant>,
}

/// Lets others in until `stopped`. Whatever runs then ends too.
pub fn listen(listener: &TcpListener, host: &Host) -> Result<(), Code> {
    listener.set_nonblocking(true).map_err(|_| "no_network")?;
    let guests: Mutex<HashMap<u64, Guest>> = Mutex::default();
    let guests = || guests.lock().unwrap_or_else(PoisonError::into_inner);
    thread::scope(|threads| {
        for number in 0.. {
            if (host.stopped)().is_some() {
                break;
            }
            for guest in guests().values().filter(|guest| guest.until.is_some_and(|until| Instant::now() > until)) {
                hang_up(&guest.stream);
            }
            let Ok((stream, from)) = listener.accept() else {
                thread::sleep(LOOK);
                continue;
            };
            let from = from.ip();
            let mut inside = guests();
            if !make_room(&mut inside, from) {
                continue;
            }
            let (Ok(()), Ok(copy)) = (stream.set_nonblocking(false), stream.try_clone()) else { continue };
            inside.insert(number, Guest { from, stream: copy, until: Some(Instant::now() + HELLO_LIMIT) });
            drop(inside);
            let guests = &guests;
            let visit = move || {
                let _counted = door::Counted::new(&stream, door::came(from));
                let shown = || {
                    if let Some(guest) = guests().get_mut(&number) {
                        guest.until = None;
                    }
                };
                let _ = welcome(Wire(stream), host, &shown);
                guests().remove(&number);
            };
            if thread::Builder::new().name("quick share guest".into()).spawn_scoped(threads, visit).is_err() {
                guests().remove(&number);
            }
        }
        while !guests().is_empty() {
            guests().values().for_each(|guest| hang_up(&guest.stream));
            thread::sleep(LOOK);
        }
    });
    Ok(())
}

/// A device that tries again after a break takes the place of its old connection. False when it is full.
fn make_room(inside: &mut HashMap<u64, Guest>, from: IpAddr) -> bool {
    if inside.values().filter(|guest| guest.from == from).count() >= MOST_EACH {
        let greeting = inside.iter().filter(|(_, guest)| guest.from == from && guest.until.is_some());
        let Some(oldest) = greeting.map(|(number, _)| *number).min() else { return false };
        if let Some(guest) = inside.remove(&oldest) {
            hang_up(&guest.stream);
        }
    }
    inside.len() < MOST
}

fn welcome(mut wire: Wire, host: &Host, shown: &dyn Fn()) -> Result<(), Code> {
    let stopped = &|| (host.stopped)().is_some();
    let _ = wire.0.set_nodelay(true);
    wire.0.set_read_timeout(Some(HELLO_LIMIT)).map_err(|_| "connection_lost")?;
    let Offline::Request(description) = Offline::read(&wire.read(LARGEST_HELLO)?).ok_or("damaged")? else {
        return Err("damaged");
    };
    let (name, kind) = describe(&description).unwrap_or((None, Kind::Other));
    let secrets = handshake::server(&mut wire)?;
    wire.write(&offline::response(true))?;
    if !read_response(&mut wire)? {
        return Err("refused");
    }
    let channel = Channel::new(wire, secrets, Side::Server)?;
    let met = greet(&channel, Side::Server, host.known, stopped)?;
    let items = wait(&channel, HELLO_LIMIT, stopped, |message| match message {
        Sharing::Introduction(items) => Some(items),
        _ => None,
    })?;
    let answer = |answer| channel.say(sharing::response(answer, &[]));
    if items.is_empty() {
        // Such as the password of a Wi-Fi.
        return answer(Answer::Unsupported).and_then(|()| channel.say_bye());
    }
    let is_ours = met != Met::Stranger && items.iter().any(|item| item.token.is_some());
    let token = |item: &Item| item.token.filter(|_| is_ours);
    let files =
        items.iter().map(|item| Offered { name: item.name.clone(), size: item.size, token: token(item) }).collect();
    let from = From { name: name.as_deref().unwrap_or_default(), kind, code: &channel.secrets.code, met };
    let mut request = match Incoming::ask(host.desk, host.tell, host.into, from, files) {
        Ok(request) => request,
        Err(code) => {
            let reason = if code == "disk_full" { Answer::NoRoom } else { Answer::Unsupported };
            return answer(reason).and_then(|()| channel.say_bye());
        }
    };
    shown();
    let result = ask(&channel, &request, stopped)
        .and_then(|()| {
            let here = request.go_on();
            channel.say(sharing::response(Answer::Accept, if is_ours { &here } else { &[] }))
        })
        .and_then(|()| {
            let mut open = HashMap::new();
            let taken = take(&channel, &items, &mut request, &mut open, host.stopped);
            open.into_iter().for_each(|(item, file)| request.rest(item, file));
            taken
        });
    if let Err(code) = result {
        request.fail(code);
        if code == "connection_lost" {
            // Saying more would sound like a "no", also when only this PC has changed its network.
            return Err(code);
        }
        // Best effort: the other side may be gone already.
        let _ = match code {
            "refused" => answer(Answer::Reject),
            "no_answer" => answer(Answer::TooLate),
            _ => channel.say(sharing::cancel()),
        };
    }
    channel.say_bye()
}

/// Waits for the user.
fn ask(channel: &Channel, request: &Incoming, stopped: &dyn Fn() -> bool) -> Result<(), Code> {
    let end = Instant::now() + ANSWER_LIMIT;
    while Instant::now() < end {
        match request.answer() {
            Some(true) => return Ok(()),
            Some(false) => return Err("refused"),
            None if stopped() => return Err("refused"),
            None if request.is_replaced() => return Err("connection_lost"),
            None => {}
        }
        match channel.next(LOOK)? {
            Some(Event::Note(_, note)) if Sharing::read(&note) == Some(Sharing::Cancel) => {
                return Err("cancelled_there");
            }
            Some(Event::Bye | Event::GivenUp) => return Err("cancelled_there"),
            // Nobody may send before the answer.
            Some(Event::Chunk(_)) => return Err("damaged"),
            _ => {}
        }
    }
    Err("no_answer")
}

fn take(
    channel: &Channel,
    items: &[Item],
    request: &mut Incoming,
    open: &mut HashMap<usize, Unfinished>,
    stopped: &dyn Fn() -> Option<Code>,
) -> Result<(), Code> {
    let find = |payload, is_file| items.iter().position(|item| item.payload == payload && item.is_file == is_file);
    let mut last = Instant::now();
    loop {
        if request.is_stopped() {
            return Err("cancelled");
        }
        if request.is_replaced() {
            return Err("connection_lost");
        }
        if let Some(code) = stopped() {
            return Err(code);
        }
        let (item, body, is_last) = match channel.next(LOOK)? {
            Some(Event::Chunk(chunk)) => {
                let item = find(chunk.payload, true).ok_or("damaged")?;
                let is_whole = request.is_whole(item);
                if !is_whole && !open.contains_key(&item) {
                    open.insert(item, request.begin(item)?);
                }
                let arrived = open.get(&item).map_or(items[item].size, Unfinished::arrived);
                if chunk.total != items[item].size || chunk.offset != arrived {
                    return Err("damaged");
                }
                if is_whole {
                    // It came before the last break, so there is only its end to hear.
                    if !chunk.last || !chunk.body.is_empty() {
                        return Err("damaged");
                    }
                    last = Instant::now();
                    if request.confirm(item)? {
                        return Ok(());
                    }
                    continue;
                }
                (item, chunk.body, chunk.last)
            }
            Some(Event::Note(payload, text)) => {
                let Some(item) = find(payload, false) else {
                    match Sharing::read(&text) {
                        Some(Sharing::Cancel) => return Err("cancelled_there"),
                        _ => continue,
                    }
                };
                open.insert(item, request.begin(item)?);
                (item, text, true)
            }
            Some(Event::Bye | Event::GivenUp) => return Err("cancelled_there"),
            None if last.elapsed() > PAUSE_LIMIT => return Err("connection_lost"),
            None => continue,
        };
        last = Instant::now();
        open.get_mut(&item).ok_or("damaged")?.write(&body)?;
        request.moved(body.len());
        if is_last && request.keep(item, open.remove(&item).ok_or("damaged")?)? {
            return Ok(());
        }
    }
}
