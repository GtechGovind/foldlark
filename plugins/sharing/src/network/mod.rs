//! The network of this PC.

mod address;

pub use address::address;

use std::{
    net::{Shutdown, TcpStream},
    os::windows::io::AsRawSocket,
};

use windows::Win32::{Foundation::HANDLE, System::IO::CancelIoEx};

/// Ends a connection, also for a thread that waits for it right now.
///
/// A wait that begins in this very moment can be missed, so call it again until that thread is done.
pub fn hang_up(stream: &TcpStream) {
    // This stops everything that starts later, but Windows does not wake who waits already.
    let _ = stream.shutdown(Shutdown::Both);
    // SAFETY: the socket is open as long as we have `stream`. It fails when nobody waits, which is fine.
    let _ = unsafe { CancelIoEx(HANDLE(stream.as_raw_socket() as *mut _), None) };
}

#[cfg(test)]
#[path = "../../tests/unit/network/mod.rs"]
mod tests;
