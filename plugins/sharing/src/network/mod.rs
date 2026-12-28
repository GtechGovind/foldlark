//! The network of this PC.

mod address;
pub mod beacon;
pub mod dns;
pub mod door;
pub mod presence;

pub use address::address;

use std::{
    net::{Shutdown, TcpStream},
    os::windows::io::AsRawSocket,
};

use windows::{
    Win32::{
        Foundation::HANDLE,
        System::{
            IO::CancelIoEx,
            SystemInformation::{ComputerNamePhysicalDnsHostname, GetComputerNameExW},
        },
    },
    core::PWSTR,
};

/// Ends a connection, also for a thread that waits for it right now.
///
/// A wait that begins in this very moment can be missed, so call it again until that thread is done.
pub fn hang_up(stream: &TcpStream) {
    // This stops everything that starts later, but Windows does not wake who waits already.
    let _ = stream.shutdown(Shutdown::Both);
    // SAFETY: the socket is open as long as we have `stream`. It fails when nobody waits, which is fine.
    let _ = unsafe { CancelIoEx(HANDLE(stream.as_raw_socket() as *mut _), None) };
}

/// Tests stay inside this PC and tell nobody outside about it. Only programs for development look at this.
pub fn is_test() -> bool {
    cfg!(debug_assertions) && std::env::var_os("FOLDLARK_SHARING_TEST").is_some()
}

/// The name that the user gave this PC.
pub fn pc_name() -> String {
    let (mut name, mut size) = ([0; 256], 256);
    // SAFETY: Windows writes at most `size` letters into `name`.
    let known =
        unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, Some(PWSTR(name.as_mut_ptr())), &mut size) };
    known.map_or_else(|_| "Windows PC".into(), |()| String::from_utf16_lossy(&name[..size as usize]))
}

#[cfg(test)]
#[path = "../../tests/unit/network/mod.rs"]
mod tests;
