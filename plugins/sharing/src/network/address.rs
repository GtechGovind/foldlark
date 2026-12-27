//! Finds the address under which a phone on the same Wi-Fi reaches this PC.

use std::net::Ipv4Addr;

use windows::Win32::{
    Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS},
    NetworkManagement::{
        IpHelper::{
            GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
            GetAdaptersAddresses, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211, IP_ADAPTER_ADDRESSES_LH,
        },
        Ndis::IfOperStatusUp,
    },
    Networking::WinSock::{AF_INET, SOCKADDR_IN},
};

use crate::files::Code;

/// The address in the network at home. A connection of a VPN has none that a phone near by could use.
pub fn address() -> Result<Ipv4Addr, Code> {
    #[cfg(debug_assertions)]
    if std::env::var_os("FOLDLARK_SHARING_TEST").is_some() {
        // Tests stay inside this PC.
        return Ok(Ipv4Addr::LOCALHOST);
    }
    let adapters = adapters()?;
    let mut found = Vec::new();
    let mut next = adapters.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    // SAFETY: Windows filled the buffer with a list whose pointers all lead into it, or are null at the end.
    while let Some(adapter) = unsafe { next.as_ref() } {
        next = adapter.Next;
        let is_real = [IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211].contains(&adapter.IfType);
        if !is_real || adapter.OperStatus != IfOperStatusUp || adapter.FirstGatewayAddress.is_null() {
            continue;
        }
        // SAFETY: as above.
        if let Some(address) = unsafe { adapter.FirstUnicastAddress.as_ref() } {
            // SAFETY: we asked only for addresses of this kind.
            let address = unsafe { (*address.Address.lpSockaddr.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr };
            found.push((adapter.Ipv4Metric, Ipv4Addr::from(u32::from_be(address))));
        }
    }
    // Windows gives the network it likes most the lowest number.
    found.into_iter().min().map(|(_, address)| address).ok_or("no_network")
}

fn adapters() -> Result<Vec<u64>, Code> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 16 * 1024;
    // The list can grow between two calls.
    for _ in 0..4 {
        let mut buffer = vec![0_u64; (size as usize).div_ceil(8)];
        // SAFETY: the buffer has at least `size` bytes and the right alignment.
        let result =
            unsafe { GetAdaptersAddresses(AF_INET.0.into(), flags, None, Some(buffer.as_mut_ptr().cast()), &mut size) };
        match result {
            result if result == ERROR_SUCCESS.0 => return Ok(buffer),
            result if result == ERROR_BUFFER_OVERFLOW.0 => {}
            _ => break,
        }
    }
    Err("no_network")
}
