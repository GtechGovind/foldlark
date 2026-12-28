//! While the panel is open or receiving is on: this PC can be seen, takes files, and looks for others.

use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
    thread::{self, Scope},
    time::{Duration, Instant},
};

use backend_core::logs::ledger::{self, Purpose};
use plugin_api::sharing::{Device, Kind, Nearby};

use crate::{
    crypto::text,
    desk::{Desk, Tell},
    files::Code,
    network::{address, beacon::Beacon, dns, door, is_test, pc_name, presence},
    quick::{self, Me, SERVICE},
};

const LOOK: Duration = Duration::from_millis(200);
/// The Wi-Fi may change while the panel is open.
const CHECK_ADDRESS: Duration = Duration::from_secs(3);
/// Windows PCs are asked this often, and are gone when they miss that many questions.
const ASK_EACH: Duration = Duration::from_secs(4);
const MISSES: u32 = 3;
/// Where devices ask all others for a service (RFC 6762).
const DNS: &str = "224.0.0.251";

/// Devices that files can be sent to now, by their number.
#[derive(Default)]
pub struct Book(Mutex<HashMap<String, SocketAddr>>);

impl Book {
    pub fn address(&self, device: &str) -> Option<SocketAddr> {
        self.lock().get(device).copied()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, SocketAddr>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Around<'a> {
    pub into: &'a Path,
    pub search: bool,
    pub desk: &'a Desk,
    pub book: &'a Book,
    pub tell: Tell<'a>,
    pub stopped: &'a (dyn Fn() -> bool + Sync),
}

impl Around<'_> {
    /// Until it is stopped. Begins again when the network changes.
    pub fn run(&self) -> Result<(), Code> {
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
        let is_over = || {
            if (self.stopped)() {
                return true;
            }
            let mut next = next_check.lock().unwrap_or_else(PoisonError::into_inner);
            if Instant::now() < *next {
                return false;
            }
            *next = Instant::now() + CHECK_ADDRESS;
            let changed = crate::network::address() != Ok(here);
            if changed {
                // Everybody who asks gets the same answer.
                *next = Instant::now();
            }
            changed
        };
        // Windows itself asks and answers there. Everybody in the network hears it.
        let _asks = (!is_test()).then(|| ledger::connect(DNS, Purpose::Nearby));
        let seen = Seen { around: self, devices: Mutex::default() };
        thread::scope(|threads| {
            let _shown = if is_test() {
                if self.search {
                    // Tests send to themselves.
                    seen.put(me.id.clone(), device(&me.id, Some(me.name.clone()), Kind::Computer), Some(address));
                }
                None
            } else {
                let shown = dns::Shown::new(&me.record(), SERVICE, address, ("n", &text(&me.description)));
                if self.search {
                    threads.spawn(|| self.find_phones(&seen, &me, &is_over, threads));
                    threads.spawn(|| self.find_pcs(&seen, here, &is_over));
                }
                self.or_say(shown)
            };
            quick::listen(&listener, self.into, self.desk, self.tell, &is_over)
        })?;
        self.book.lock().clear();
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
                    let described = found.texts.get("n").and_then(|text| crate::crypto::bytes(text));
                    if let Some((name, kind)) = described.and_then(|bytes| quick::describe(&bytes)) {
                        seen.put(id.clone(), device(&id, name, kind), Some(found.address));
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
                seen.put(pc.id.clone(), device(&pc.id, Some(pc.name), Kind::Windows), None);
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

fn device(id: &str, name: Option<String>, kind: Kind) -> Device {
    Device { id: id.into(), name: name.unwrap_or_default(), kind }
}

/// Everybody who is near now. Tells the app about each change.
struct Seen<'a> {
    around: &'a Around<'a>,
    devices: Mutex<HashMap<String, Device>>,
}

impl Seen<'_> {
    fn put(&self, id: String, device: Device, address: Option<SocketAddr>) {
        if let Some(address) = address {
            self.around.book.lock().insert(id.clone(), address);
        }
        let mut devices = self.lock();
        if devices.insert(id, device.clone()) != Some(device) {
            self.say(&devices);
        }
    }

    fn remove(&self, id: &str) {
        self.around.book.lock().remove(id);
        let mut devices = self.lock();
        if devices.remove(id).is_some() {
            self.say(&devices);
        }
    }

    fn say(&self, devices: &HashMap<String, Device>) {
        let mut devices: Vec<_> = devices.values().cloned().collect();
        devices.sort_by_cached_key(|device| (device.name.to_lowercase(), device.id.clone()));
        (self.around.tell)(Nearby::Devices(devices));
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Device>> {
        self.devices.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
