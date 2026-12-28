//! Where other devices reach this PC, and the list of connections with those that did.

use std::{
    net::{IpAddr, Ipv4Addr, TcpListener, TcpStream},
    os::windows::io::AsRawSocket,
    sync::Arc,
};

use backend_core::logs::ledger::{self, Connection, Purpose};
use windows::Win32::Networking::WinSock::{SIO_TCP_INFO, SOCKET, TCP_INFO_v0, WSAIoctl};

use crate::files::Code;

/// Others can connect to it. Each one that is let in gets a line from [`came`].
pub fn open(address: Ipv4Addr) -> Result<TcpListener, Code> {
    TcpListener::bind((address, 0)).map_err(|_| "no_network")
}

/// The line in the list of connections for a device that is let in.
pub fn came(from: IpAddr) -> Arc<Connection> {
    Arc::new(ledger::connect(&from.to_string(), Purpose::Sharing))
}

/// Adds to the line, at its end, how much went through a connection.
pub struct Counted {
    stream: TcpStream,
    line: Arc<Connection>,
}

impl Counted {
    /// `None` when Windows has no room for another handle. Then the line has no numbers.
    pub fn new(stream: &TcpStream, line: Arc<Connection>) -> Option<Self> {
        Some(Self { stream: stream.try_clone().ok()?, line })
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        let (sent, received) = traffic(&self.stream).unwrap_or_default();
        self.line.sent(sent);
        self.line.received(received);
    }
}

/// Bytes sent and received so far, as Windows counts them. Before Windows 10 version 1703 it does not.
fn traffic(stream: &TcpStream) -> Option<(u64, u64)> {
    let version = 0_u32;
    let (mut info, mut size) = (TCP_INFO_v0::default(), 0);
    // SAFETY: the socket is open as long as we have `stream`, and the sizes are those of the two structures.
    let result = unsafe {
        WSAIoctl(
            SOCKET(stream.as_raw_socket() as usize),
            SIO_TCP_INFO,
            Some((&raw const version).cast()),
            size_of_val(&version) as u32,
            Some((&raw mut info).cast()),
            size_of_val(&info) as u32,
            &mut size,
            None,
            None,
        )
    };
    (result == 0).then_some((info.BytesOut, info.BytesIn))
}

#[cfg(test)]
#[path = "../../tests/unit/network/door.rs"]
mod tests;
