//! While the panel is open or receiving is on: this PC can be seen, takes files, and looks for others.

use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    path::Path,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread::{self, Scope},
    time::{Duration, Instant},
};

use backend_core::logs::ledger::{self, Purpose};
use plugin_api::sharing::{Device, Kind, Known, Nearby};

use crate::{
    crypto::text,
    desk::{Desk, Tell},
    files::Code,
    network::{address, beacon::Beacon, dns, door, is_test, pc_name, presence},
    quick::{self, Host, Me, Peer, SERVICE, TAGS},
};

const LOOK: Duration = Duration::from_millis(200);
/// The Wi-Fi may change while the panel is open.
const CHECK_ADDRESS: Duration = Duration::from_secs(3);
/// Windows PCs are asked this often, and are gone when they miss that many questions.
const ASK_EACH: Duration = Duration::from_secs(4);
const MISSES: u32 = 3;
/// "Always receive" may run for weeks.
const CLEAN_EACH: Duration = Duration::from_secs(24 * 60 * 60);
/// Where devices ask all others for a service (RFC 6762).
const DNS: &str = "224.0.0.251";

/// Devices that files can be sent to now, by their number.
#[derive(Default)]
pub struct Book {
    /// With the number of the [`Around`] that found them. An old one may end after a new one has begun.
    peers: Mutex<HashMap<String, (u64, Peer)>>,
    next: AtomicU64,
}

impl Book {
    pub fn peer(&self, device: &str) -> Option<Peer> {
        self.lock().get(device).map(|(_, peer)| peer.clone())
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, (u64, Peer)>> {
        self.peers.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Around<'a> {
    pub into: &'a Path,
    pub search: bool,
    pub known: Option<&'a [Known]>,
    pub desk: &'a Desk,
    pub book: &'a Book,
    pub tell: Tell<'a>,
    pub stopped: &'a (dyn Fn() -> bool + Sync),
}

impl Around<'_> {
    /// Until it is stopped. Begins again when the network changes.
    pub fn run(&self) -> Result<(), Code> {
        self.desk.kept.clean_up();
        let _beacon = if self.search && !is_test() { self.or_say(Beacon::new()) } else { None };
        let mut limited = false;
        while !(self.stopped)() {
            match address().and_then(|address| self.on(address)) {
                Ok(()) => limited = false,
                Err(code) => {
                    // Said once, and tried again until there is a network.
                    if !std::mem::replace(&mut limited, true) {
                        (self.tell)(Nearby::Devices(Vec::new()));
                        (self.tell)(Nearby::Limited(code.into()));
                    }
                    self.sleep(CHECK_ADDRESS);
                }
            }
        }
        Ok(())
    }

    /// While this PC has this address.
    fn on(&self, here: Ipv4Addr) -> Result<(), Code> {
        let listener = door::open(here)?;
        let address = listener.local_addr().map_err(|_| "no_network")?;
        let me = Me::new(&pc_name())?;
        // It also takes back that there was no network.
        (self.tell)(Nearby::Devices(Vec::new()));
        let next_check = Mutex::new(Instant::now() + CHECK_ADDRESS);
        let next_clean = Mutex::new(Instant::now() + CLEAN_EACH);
        let why_over = || {
            if (self.stopped)() {
                return Some("cancelled");
            }
            let mut next = next_check.lock().unwrap_or_else(PoisonError::into_inner);
            if Instant::now() < *next {
                return None;
            }
            *next = Instant::now() + CHECK_ADDRESS;
            let mut clean = next_clean.lock().unwrap_or_else(PoisonError::into_inner);
            if Instant::now() > *clean {
                *clean = Instant::now() + CLEAN_EACH;
                self.desk.kept.clean_up();
            }
            let changed = crate::network::address() != Ok(here);
            if changed {
                // Everybody who asks gets the same answer.
                *next = Instant::now();
            }
            changed.then_some("connection_lost")
        };
        let is_over = || why_over().is_some();
        // Windows itself asks and answers there. Everybody in the network hears it.
        let _asks = (!is_test()).then(|| ledger::connect(DNS, Purpose::Nearby));
        let run = self.book.next.fetch_add(1, Ordering::Relaxed);
        let seen = Seen { around: self, run, devices: Mutex::default() };
        let tags = self.known.map(|known| quick::tags(known, &me.description)).transpose()?;
        thread::scope(|threads| {
            let _shown = if is_test() {
                if self.search {
                    // Tests send to themselves.
                    seen.found(&me.id, &me.description, tags.as_ref(), address);
                }
                None
            } else {
                let description = text(&me.description);
                let texts = [("n", &description)].into_iter().chain(tags.iter().map(|tags| (TAGS, tags)));
                let texts: Vec<_> = texts.map(|(name, text)| (name, text.as_str())).collect();
                let shown = dns::Shown::new(&me.record(), SERVICE, address, &texts);
                if self.search {
                    threads.spawn(|| self.find_phones(&seen, &me, &is_over, threads));
                    threads.spawn(|| self.find_pcs(&seen, here, &is_over));
                }
                self.or_say(shown)
            };
            let Self { into, known, desk, tell, .. } = *self;
            quick::listen(&listener, &Host { into, known, desk, tell, stopped: &why_over })
        })?;
        self.book.lock().retain(|_, (by, _)| *by != run);
        Ok(())
    }

    fn find_phones<'s, 'e>(
        &'s self,
        seen: &'s Seen,
        me: &'s Me,
        is_over: &'s (dyn Fn() -> bool + Sync),
        threads: &'s Scope<'s, 'e>,
    ) {
        let Some(search) = self.or_say(dns::Search::new(SERVICE)) else { return };
        // Records that somebody looks up now, or that are known.
        let mut known: HashMap<String, String> = HashMap::new();
        while !is_over() {
            let names = search.names();
            known.retain(|name, id| {
                let there = names.contains(name);
                if !there {
                    seen.remove(id);
                }
                there
            });
            for name in names {
                let Some(id) = name.split('.').next().and_then(quick::id).filter(|id| *id != me.id) else { continue };
                if known.contains_key(&name) {
                    continue;
                }
                known.insert(name.clone(), id.clone());
                threads.spawn(move || {
                    // A phone that has just come may need a second question.
                    let found = (0..3).take_while(|_| !is_over()).find_map(|_| dns::resolve(&name, is_over));
                    let Some(found) = found else { return };
                    if let Some(description) = found.texts.get("n").and_then(|text| crate::crypto::bytes(text)) {
                        seen.found(&id, &description, found.texts.get(TAGS), found.address);
                    }
                });
            }
            thread::sleep(LOOK);
        }
    }

    fn find_pcs(&self, seen: &Seen, here: Ipv4Addr, is_over: &(dyn Fn() -> bool + Sync)) {
        let _line = ledger::connect(&Ipv4Addr::BROADCAST.to_string(), Purpose::Nearby);
        let socket = UdpSocket::bind((here, 0)).and_then(|socket| socket.set_broadcast(true).map(|()| socket));
        let Ok(socket) = socket else { return };
        let mine = pc_name();
        let mut known: HashMap<String, u32> = HashMap::new();
        while !is_over() {
            let to = (Ipv4Addr::BROADCAST, presence::PORT).into();
            let found = presence::ask(&socket, to, Duration::from_millis(700)).unwrap_or_default();
            for pc in found.into_iter().filter(|pc| !pc.name.eq_ignore_ascii_case(&mine)) {
                known.insert(pc.id.clone(), 0);
                seen.put(Device { id: pc.id, name: pc.name, kind: Kind::Windows, known: None }, None);
            }
            known.retain(|id, missed| {
                *missed += 1;
                if *missed > MISSES {
                    seen.remove(id);
                }
                *missed <= MISSES
            });
            let next = Instant::now() + ASK_EACH;
            while Instant::now() < next && !is_over() {
                thread::sleep(LOOK);
            }
        }
    }

    fn or_say<T>(&self, result: Result<T, Code>) -> Option<T> {
        result.map_err(|code| (self.tell)(Nearby::Limited(code.into()))).ok()
    }

    fn sleep(&self, time: Duration) {
        let end = Instant::now() + time;
        while Instant::now() < end && !(self.stopped)() {
            thread::sleep(LOOK);
        }
    }
}

/// Everybody who is near now. Tells the app about each change.
struct Seen<'a> {
    around: &'a Around<'a>,
    run: u64,
    devices: Mutex<HashMap<String, Device>>,
}

impl Seen<'_> {
    /// A device that says what it is. Only one with this app has `tags`.
    fn found(&self, id: &str, description: &[u8], tags: Option<&String>, address: SocketAddr) {
        let Some((name, kind)) = quick::describe(description) else { return };
        let known = tags.and_then(|tags| quick::recognise(self.around.known?, tags, description));
        let name = name.unwrap_or_default();
        let peer = Peer { name: name.clone(), address, is_ours: tags.is_some(), known: known.clone() };
        self.put(Device { id: id.into(), name, kind, known }, Some(peer));
    }

    fn put(&self, device: Device, peer: Option<Peer>) {
        if let Some(peer) = peer {
            self.around.book.lock().insert(device.id.clone(), (self.run, peer));
        }
        let mut devices = self.lock();
        if devices.insert(device.id.clone(), device.clone()) != Some(device) {
            self.say(&devices);
        }
    }

    fn remove(&self, id: &str) {
        let mut peers = self.around.book.lock();
        if peers.get(id).is_some_and(|(by, _)| *by == self.run) {
            peers.remove(id);
        }
        drop(peers);
        let mut devices = self.lock();
        if devices.remove(id).is_some() {
            self.say(&devices);
        }
    }

    fn say(&self, devices: &HashMap<String, Device>) {
        let mut devices: Vec<_> = devices.values().cloned().collect();
        devices.sort_by_cached_key(|device| (device.known.is_none(), device.name.to_lowercase(), device.id.clone()));
        (self.around.tell)(Nearby::Devices(devices));
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Device>> {
        self.devices.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
