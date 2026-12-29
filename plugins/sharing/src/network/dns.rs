//! Finds devices on the Wi-Fi and shows this PC to them. Windows does the mDNS part of it.

use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    net::{Ipv4Addr, SocketAddr},
    ptr::null_mut,
    sync::{
        Mutex, PoisonError,
        mpsc::{SyncSender, sync_channel},
    },
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::DNS_REQUEST_PENDING,
        NetworkManagement::Dns::{
            DNS_QUERY_REQUEST_VERSION1, DNS_RECORDW, DNS_SERVICE_BROWSE_REQUEST, DNS_SERVICE_BROWSE_REQUEST_0,
            DNS_SERVICE_CANCEL, DNS_SERVICE_INSTANCE, DNS_SERVICE_REGISTER_REQUEST, DNS_SERVICE_RESOLVE_REQUEST,
            DNS_TYPE_PTR, DnsFree, DnsFreeRecordList, DnsServiceBrowse, DnsServiceBrowseCancel,
            DnsServiceConstructInstance, DnsServiceDeRegister, DnsServiceFreeInstance, DnsServiceRegister,
            DnsServiceResolve, DnsServiceResolveCancel,
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

use crate::files::Code;

/// Windows needs a moment to ask on the network and to answer.
const LIMIT: Duration = Duration::from_secs(5);
/// Nobody has so many devices at home. More come only from someone who wants to fill our memory.
const MOST: usize = 64;

/// What a device says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub address: SocketAddr,
    pub texts: HashMap<String, String>,
}

/// Shows a service of this PC until it is dropped.
pub struct Shown(Instance);

struct Instance(*mut DNS_SERVICE_INSTANCE);

// SAFETY: it is only memory, which Windows reads and nobody changes.
unsafe impl Send for Instance {}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: Windows made it for us, and it is freed once.
        unsafe { DnsServiceFreeInstance(self.0) };
    }
}

impl Shown {
    /// `record` and `service` together are the full name, such as `me._http._tcp.local`.
    pub fn new(record: &str, service: &str, address: SocketAddr, texts: &[(&str, &str)]) -> Result<Self, Code> {
        const NO: Code = "not_visible";
        let SocketAddr::V4(address) = address else { return Err(NO) };
        let name = HSTRING::from(format!("{record}.{service}"));
        // A name of its own, because Windows shows the real one with other addresses.
        let host = HSTRING::from(format!("{}.local", record.to_lowercase().replace('_', "-")));
        let ip = number(*address.ip());
        let texts: Vec<_> = texts.iter().map(|(key, value)| (HSTRING::from(*key), HSTRING::from(*value))).collect();
        let (keys, values): (Vec<_>, Vec<_>) =
            texts.iter().map(|(key, value)| (PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()))).unzip();
        // SAFETY: all texts and lists live during the call, and Windows copies them.
        let instance = unsafe {
            let (count, keys, values) = (keys.len() as u32, keys.as_ptr(), values.as_ptr());
            DnsServiceConstructInstance(&name, &host, Some(&ip), None, address.port(), 0, 0, count, keys, values)
        };
        if instance.is_null() {
            return Err(NO);
        }
        let shown = Self(Instance(instance));
        shown.ask(true).then_some(shown).ok_or(NO)
    }

    /// Starts or ends it, and waits until Windows has done so.
    fn ask(&self, show: bool) -> bool {
        let (send, done) = sync_channel::<bool>(1);
        let request = DNS_SERVICE_REGISTER_REQUEST {
            Version: DNS_QUERY_REQUEST_VERSION1.0,
            pServiceInstance: self.0.0,
            pRegisterCompletionCallback: Some(registered),
            pQueryContext: Box::into_raw(Box::new(send)).cast(),
            ..Default::default()
        };
        // SAFETY: Windows calls `registered` exactly once when it says "pending", and that frees the sender.
        let status =
            unsafe { if show { DnsServiceRegister(&request, None) } else { DnsServiceDeRegister(&request, None) } };
        if status != DNS_REQUEST_PENDING.cast_unsigned() {
            // SAFETY: nobody else will use it now.
            drop(unsafe { Box::from_raw(request.pQueryContext.cast::<SyncSender<bool>>()) });
            return false;
        }
        done.recv_timeout(if show { LIMIT } else { Duration::from_secs(1) }).unwrap_or(false)
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.ask(false);
    }
}

unsafe extern "system" fn registered(status: u32, context: *const c_void, instance: *const DNS_SERVICE_INSTANCE) {
    // SAFETY: the context is the sender of `ask`, and this is called once.
    let done = unsafe { Box::from_raw(context.cast_mut().cast::<SyncSender<bool>>()) };
    let _ = done.try_send(status == 0);
    if !instance.is_null() {
        // SAFETY: Windows made this copy for us.
        unsafe { DnsServiceFreeInstance(instance) };
    }
}

/// Looks for a service until it is dropped.
pub struct Search {
    /// Windows writes here while the search runs, so it stays in its place.
    seen: *mut Mutex<HashSet<String>>,
    cancel: Box<DNS_SERVICE_CANCEL>,
}

// SAFETY: `seen` is only used through its lock.
unsafe impl Send for Search {}

impl Search {
    pub fn new(service: &str) -> Result<Self, Code> {
        let name = HSTRING::from(service);
        let seen = Box::into_raw(Box::new(Mutex::new(HashSet::new())));
        let mut cancel = Box::new(DNS_SERVICE_CANCEL::default());
        let request = DNS_SERVICE_BROWSE_REQUEST {
            Version: DNS_QUERY_REQUEST_VERSION1.0,
            InterfaceIndex: 0,
            QueryName: PCWSTR(name.as_ptr()),
            Anonymous: DNS_SERVICE_BROWSE_REQUEST_0 { pBrowseCallback: Some(browsed) },
            pQueryContext: seen.cast(),
        };
        // SAFETY: the name lives during the call. `seen` and `cancel` stay until the search has ended.
        let status = unsafe { DnsServiceBrowse(&request, &mut *cancel) };
        if status == DNS_REQUEST_PENDING {
            return Ok(Self { seen, cancel });
        }
        // SAFETY: Windows does not use it when it did not start.
        drop(unsafe { Box::from_raw(seen) });
        Err("no_search")
    }

    /// The full names of all records that are there now.
    pub fn names(&self) -> Vec<String> {
        // SAFETY: it lives as long as the search.
        let seen = unsafe { &*self.seen }.lock().unwrap_or_else(PoisonError::into_inner);
        let mut names: Vec<_> = seen.iter().cloned().collect();
        names.sort_unstable();
        names
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        // SAFETY: the search runs, and `cancel` is what Windows gave for it. A last call may still be on its way
        // on another thread, so the small map is given up and never freed.
        unsafe { DnsServiceBrowseCancel(&*self.cancel) };
    }
}

unsafe extern "system" fn browsed(status: u32, context: *const c_void, records: *const DNS_RECORDW) {
    // SAFETY: the context is the map of a search, which is never freed.
    let seen = unsafe { &*context.cast::<Mutex<HashSet<String>>>() };
    let mut next = records;
    // SAFETY: Windows gives a list that ends with null. Each record is as it says.
    while let Some(record) = unsafe { next.as_ref() }.filter(|_| status == 0) {
        next = record.pNext;
        if record.wType == DNS_TYPE_PTR.0
            // SAFETY: a record of this type holds a name.
            && let Ok(name) = unsafe { record.Data.PTR.pNameHost.to_string() }
        {
            let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
            // A device that says goodbye sends its record with no time left.
            if record.dwTtl == 0 {
                seen.remove(&name);
            } else if seen.len() < MOST {
                seen.insert(name);
            }
        }
    }
    if !records.is_null() {
        // SAFETY: Windows leaves the list to us.
        unsafe { DnsFree(Some(records.cast()), DnsFreeRecordList) };
    }
}

/// Windows keeps the four parts of an address in their order in memory.
fn ip(address: u32) -> Ipv4Addr {
    address.to_ne_bytes().into()
}

fn number(address: Ipv4Addr) -> u32 {
    u32::from_ne_bytes(address.octets())
}

/// Asks a device for its address and what else it says. Takes up to a few seconds, or until `stopped`.
pub fn resolve(record: &str, stopped: &dyn Fn() -> bool) -> Option<Found> {
    let mut name: Vec<u16> = record.encode_utf16().chain([0]).collect();
    let (send, found) = sync_channel::<Option<Found>>(1);
    let context: *mut SyncSender<Option<Found>> = Box::into_raw(Box::new(send));
    let request = DNS_SERVICE_RESOLVE_REQUEST {
        Version: DNS_QUERY_REQUEST_VERSION1.0,
        InterfaceIndex: 0,
        QueryName: PWSTR(name.as_mut_ptr()),
        pResolveCompletionCallback: Some(resolved),
        pQueryContext: context.cast(),
    };
    let mut cancel = DNS_SERVICE_CANCEL { reserved: null_mut() };
    // SAFETY: Windows copies the name. It calls `resolved` once when it says "pending", also after a cancel, and
    // that frees the sender.
    let status = unsafe { DnsServiceResolve(&request, &mut cancel) };
    if status != DNS_REQUEST_PENDING {
        // SAFETY: nobody else will use it now.
        drop(unsafe { Box::from_raw(context) });
        return None;
    }
    let end = Instant::now() + LIMIT;
    while Instant::now() < end && !stopped() {
        if let Ok(found) = found.recv_timeout(Duration::from_millis(50)) {
            return found;
        }
    }
    // SAFETY: `cancel` is what Windows gave for this question.
    unsafe { DnsServiceResolveCancel(&cancel) };
    // Its answer may have come in this moment.
    found.recv_timeout(Duration::from_secs(1)).ok().flatten()
}

unsafe extern "system" fn resolved(status: u32, context: *const c_void, instance: *const DNS_SERVICE_INSTANCE) {
    // SAFETY: the context is the sender of `resolve`, and this is called once.
    let send = unsafe { Box::from_raw(context.cast_mut().cast::<SyncSender<Option<Found>>>()) };
    // SAFETY: null or an instance that is ours.
    let found = unsafe { instance.as_ref() }.filter(|_| status == 0).and_then(|instance| {
        // SAFETY: null or an address inside the instance.
        let address = unsafe { instance.ip4Address.as_ref() }?;
        let mut texts = HashMap::new();
        for at in 0..(instance.dwPropertyCount as usize).min(MOST) {
            // SAFETY: both lists have that many entries. A value may be null.
            let (key, value) = unsafe { (*instance.keys.add(at), *instance.values.add(at)) };
            if !key.is_null() && !value.is_null() {
                // SAFETY: both are texts with a zero at the end.
                if let (Ok(key), Ok(value)) = unsafe { (key.to_string(), value.to_string()) } {
                    texts.insert(key, value);
                }
            }
        }
        Some(Found { address: (ip(*address), instance.wPort).into(), texts })
    });
    let _ = send.try_send(found);
    if !instance.is_null() {
        // SAFETY: Windows made it for us.
        unsafe { DnsServiceFreeInstance(instance) };
    }
}

#[cfg(test)]
#[path = "../../tests/unit/network/dns.rs"]
mod tests;
