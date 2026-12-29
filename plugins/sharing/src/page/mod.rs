//! A page for any phone with a browser. The QR code on the screen of this PC leads to it.
//!
//! It works for one phone, and closes after ten minutes. A transfer that runs at that moment may finish.

mod gate;
mod give;
mod http;
mod qr;
mod take;

use std::{
    collections::HashMap,
    net::{IpAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use plugin_api::sharing::{Kind, Nearby, Page};
use serde_json::json;

use crate::{
    crypto::{random, text},
    desk::{Desk, Tell},
    files::{Code, all_in_one, look},
    network::{door, hang_up},
};
use gate::{Gate, Guest};
use give::Give;
use http::Talk;
use take::Take;

const OPEN_FOR: Duration = Duration::from_secs(600);
/// How often we look for the next guest and for a stop.
const LOOK: Duration = Duration::from_millis(15);
/// Connections at the same time, of one device and of all. Nobody can keep the phone out by opening many.
const MOST_EACH: usize = 12;
const MOST: usize = 64;

const PAGE: &str = include_str!("page.html");
const STYLE: &str = include_str!("page.css");
const SCRIPT: &str = include_str!("page.js");
/// The phone takes its own language.
const TEXTS: &str = concat!(
    "{\"en\":",
    include_str!("../../../../assets/languages/en-phone.json"),
    ",\"de\":",
    include_str!("../../../../assets/languages/de-phone.json"),
    "}"
);

/// What one page is for.
pub struct Order<'a> {
    /// Files for the phone. Without any, the phone gives files to this PC.
    pub items: Vec<PathBuf>,
    pub into: PathBuf,
    pub desk: &'a Desk,
    pub tell: Tell<'a>,
    pub stopped: &'a (dyn Fn() -> bool + Sync),
}

struct Shop<'a> {
    gate: &'a Gate,
    /// Where we are, as it is in the address.
    host: String,
    side: Side<'a>,
    tell: Tell<'a>,
}

enum Side<'a> {
    Give(Give<'a>),
    Take(Box<Take<'a>>),
}

/// Shows the page until it is no longer needed. `listener` is on the address that the phone reaches.
pub fn serve(listener: &TcpListener, order: Order) -> Result<(), Code> {
    let Order { items, into, desk, tell, stopped } = order;
    let gate = Gate::new()?;
    let side = if items.is_empty() {
        Side::Take(Take::new(desk, tell, into, &gate.code).into())
    } else {
        let files = look(&items, stopped)?;
        let all = if items.len() > 1 { Some(all_in_one(&items, "files.zip", stopped)?) } else { None };
        Side::Give(Give::new(files, all, tell))
    };
    let Ok(std::net::SocketAddr::V4(here)) = listener.local_addr() else { return Err("no_network") };
    listener.set_nonblocking(true).map_err(|_| "no_network")?;
    let shop = Shop { gate: &gate, host: here.to_string(), side, tell };
    let address = format!("http://{here}/{}", gate.secret());
    let picture = qr::draw(&address).ok_or("no_network")?;
    tell(Nearby::Page(Page { address, picture, open_for: OPEN_FOR.as_secs() }));
    welcome(listener, &shop, stopped, OPEN_FOR);
    Ok(())
}

/// Lets guests in, each on its own thread.
fn welcome(listener: &TcpListener, shop: &Shop, stopped: &(dyn Fn() -> bool + Sync), open_for: Duration) {
    let end = Instant::now() + open_for;
    let guests: Mutex<HashMap<u64, (IpAddr, TcpStream)>> = Mutex::default();
    let guests = || guests.lock().unwrap_or_else(PoisonError::into_inner);
    let broken = AtomicBool::new(false);
    // One line for each device, because a browser connects again and again.
    let mut lines = HashMap::new();
    thread::scope(|threads| {
        let mut next = 0;
        while !stopped() && !broken.load(Ordering::Relaxed) {
            let unneeded = shop.tick();
            if unneeded || Instant::now() >= end && !shop.is_busy() {
                break;
            }
            let Ok((stream, from)) = listener.accept() else {
                thread::sleep(LOOK);
                continue;
            };
            let mut inside = guests();
            let same = inside.values().filter(|(other, _)| *other == from.ip()).count();
            if same >= MOST_EACH || inside.len() >= MOST {
                continue;
            }
            let (Ok(()), Ok(copy)) = (stream.set_nonblocking(false), stream.try_clone()) else { continue };
            let line = lines.entry(from.ip()).or_insert_with(|| door::came(from.ip())).clone();
            next += 1;
            inside.insert(next, (from.ip(), copy));
            drop(inside);
            let number = next;
            let guests = &guests;
            let visit = move || {
                let _counted = door::Counted::new(&stream, line);
                if let Some(talk) = Talk::read(stream) {
                    shop.serve(talk, from.ip());
                }
                guests().remove(&number);
            };
            if thread::Builder::new().name("guest".into()).spawn_scoped(threads, visit).is_err() {
                guests().remove(&number);
                broken.store(true, Ordering::Relaxed);
            }
        }
        // Wakes everybody who waits for the phone. Their files are not whole and go away.
        while !guests().is_empty() {
            guests().values().for_each(|(_, stream)| hang_up(stream));
            thread::sleep(LOOK);
        }
    });
}

impl Shop<'_> {
    fn serve(&self, talk: Talk, from: IpAddr) {
        // An address of somebody else that leads here is a trick of a web page.
        if talk.head.host != self.host {
            return talk.answer("403 Forbidden", "", b"");
        }
        let path = talk.head.path.clone();
        let (key, rest) = path[1..].split_once('/').unwrap_or((&path[1..], ""));
        let (name, number) = rest.split_once('/').unwrap_or((rest, ""));
        let number = number.parse::<usize>();
        let method = talk.head.method.clone();
        match (self.gate.who(key, from), method.as_str(), name) {
            (Guest::First | Guest::Known, "GET", "") => show(talk, "200 OK", "page"),
            (Guest::First, "POST", "open") if self.gate.enter(from) => {
                let (by, _) = device(&talk.head.agent);
                (self.tell)(Nearby::Opened { by: by.into(), code: self.gate.code.clone() });
                self.welcome(talk);
            }
            (Guest::Known, "POST", "open") => self.welcome(talk),
            (Guest::Known, method, name) => self.work(talk, method, name, number.ok()),
            (Guest::Late, "GET", "") => show(talk, "410 Gone", "used"),
            (Guest::First | Guest::Late, ..) => talk.answer("410 Gone", "", b""),
            (Guest::Stranger, ..) => show(talk, "403 Forbidden", "stranger"),
        }
    }

    fn work(&self, talk: Talk, method: &str, name: &str, number: Option<usize>) {
        match (&self.side, method, name, number) {
            (Side::Give(give), "GET" | "HEAD", "file", Some(number)) => give.send(talk, number),
            (Side::Give(_), "GET", "state", _) => talk.json(&json!({ "state": "open" })),
            (Side::Take(take), "GET", "state", _) => take.state(talk),
            (Side::Take(take), "PUT", "file", Some(number)) => take.put(talk, number),
            (Side::Take(take), "GET", "file", Some(number)) => take.arrived(talk, number),
            (Side::Take(take), "POST", "cancel", _) => take.cancel(talk),
            (Side::Take(take), "POST", "offer", _) => {
                let agent = talk.head.agent.clone();
                take.offer(talk, device(&agent));
            }
            _ => talk.answer("404 Not Found", "", b""),
        }
    }

    /// Everything the page needs to know.
    fn welcome(&self, talk: Talk) {
        let give = match &self.side {
            Side::Give(give) => Some(give.list()),
            Side::Take(_) => None,
        };
        talk.json(&json!({ "pass": self.gate.pass(), "code": self.gate.code, "give": give }));
    }

    fn tick(&self) -> bool {
        match &self.side {
            Side::Give(give) => give.tick(),
            Side::Take(take) => {
                take.tick();
                false
            }
        }
    }

    fn is_busy(&self) -> bool {
        match &self.side {
            Side::Give(give) => give.is_busy(),
            Side::Take(take) => take.is_busy(),
        }
    }
}

/// Sends the page. Only the script and the look that are part of it may run.
fn show(talk: Talk, status: &str, kind: &str) {
    let Ok(once) = random::<16>().map(|bytes| text(&bytes)) else { return };
    let page = PAGE
        .replace("{once}", &once)
        .replace("{kind}", kind)
        .replace("{style}", STYLE)
        .replace("{texts}", TEXTS)
        .replace("{script}", SCRIPT);
    let head = format!(
        "Content-Type: text/html; charset=utf-8\r\nContent-Security-Policy: default-src 'none'; style-src \
         'nonce-{once}'; script-src 'nonce-{once}'; connect-src 'self'; img-src data:; form-action 'none'; base-uri 'none'; \
         frame-ancestors 'none'\r\n"
    );
    talk.answer(status, &head, page.as_bytes());
}

/// What browsers say about themselves. The names of products are the same in every language.
fn device(agent: &str) -> (&'static str, Kind) {
    let known = [
        ("iPhone", "iPhone", Kind::Phone),
        ("iPad", "iPad", Kind::Tablet),
        ("Android", "Android", Kind::Phone),
        ("Windows", "Windows", Kind::Computer),
        ("Macintosh", "Mac", Kind::Computer),
        ("Linux", "Linux", Kind::Computer),
    ];
    let found = known.into_iter().find(|(sign, ..)| agent.contains(sign));
    found.map_or(("", Kind::Other), |(_, name, kind)| (name, kind))
}

#[cfg(test)]
#[path = "../../tests/unit/page/mod.rs"]
mod tests;
