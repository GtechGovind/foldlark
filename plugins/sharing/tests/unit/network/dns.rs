use std::thread;

use windows::{
    Win32::NetworkManagement::Dns::{DNS_QUERY_STANDARD, DNS_TYPE_A, DnsQuery_W},
    core::w,
};

use super::*;
use crate::crypto::{random, text};

/// Windows does not answer questions about services of its own PC, so only a second device can show that
/// [`resolve`] as a whole works. These tests cover its parts.
///
/// Uses a service of its own that leads to nothing, so no device nearby shows it.
#[test]
fn a_service_is_found_until_it_is_gone() {
    let name = text(&random::<6>().unwrap()).replace(['-', '_'], "x");
    let service = format!("_t{}._tcp.local", &name.to_lowercase()[..6]);
    let search = Search::new(&service).unwrap();
    let address: SocketAddr = "127.0.0.1:4711".parse().unwrap();
    let Ok(shown) = Shown::new("abcdef", &service, address, &[("n", "hello-_W"), ("u", "more")]) else {
        // A PC without any network, such as the one that runs the checks.
        return;
    };
    let until = |wanted: usize| {
        let end = Instant::now() + Duration::from_secs(15);
        while search.names().len() != wanted && Instant::now() < end {
            thread::sleep(Duration::from_millis(50));
        }
        search.names()
    };
    let names = until(1);
    assert_eq!(names, [format!("abcdef.{service}")]);
    drop(shown);
    assert!(until(0).is_empty());
}

#[test]
fn a_device_that_is_gone_is_not_resolved() {
    assert_eq!(resolve("nobody._txxxxxx._tcp.local", &|| false), None);
}

#[test]
fn addresses_have_the_order_that_windows_uses() {
    let mut records = null_mut();
    // SAFETY: Windows gives a list that we free below.
    unsafe {
        let status = DnsQuery_W(&HSTRING::from("localhost"), DNS_TYPE_A, DNS_QUERY_STANDARD, None, &mut records, None);
        assert_eq!((status.0, (*records).wType), (0, DNS_TYPE_A.0));
        assert_eq!(ip((*records).Data.A.IpAddress), Ipv4Addr::LOCALHOST);
        DnsFree(Some(records.cast()), DnsFreeRecordList);
    }
}

#[test]
fn an_answer_is_read_whole_or_not_at_all() {
    let ask = |status, instance| {
        let (send, found) = sync_channel::<Option<Found>>(1);
        // SAFETY: the same as Windows does: one call with the sender, and an instance that is given away.
        unsafe { resolved(status, Box::into_raw(Box::new(send)).cast(), instance) };
        found.recv().unwrap()
    };
    let instance = |address: Option<Ipv4Addr>| {
        let address = address.map(number);
        let (keys, values) = ([w!("n"), w!("x")], [w!("AbC-_"), PCWSTR::null()]);
        // SAFETY: everything lives during the call.
        unsafe {
            let address = address.as_ref().map(|address| &raw const *address);
            let (keys, values) = (keys.as_ptr(), values.as_ptr());
            DnsServiceConstructInstance(
                w!("a._b._tcp.local"),
                w!("a.local"),
                address,
                None,
                4711,
                0,
                0,
                2,
                keys,
                values,
            )
        }
    };
    let found = ask(0, instance(Some([192, 0, 2, 9].into()))).unwrap();
    assert_eq!(found.address, "192.0.2.9:4711".parse().unwrap());
    assert_eq!(found.texts["n"], "AbC-_");
    assert_eq!(ask(0, instance(None)), None);
    assert_eq!(ask(9003, null_mut()), None);
}
