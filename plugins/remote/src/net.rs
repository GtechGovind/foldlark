//! Connecting, without waiting longer than the user wants.

use std::{
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    sync::mpsc::{RecvTimeoutError, channel},
    thread,
    time::Duration,
};

use backend_core::logs::ledger::{self, Connection, Purpose};

use crate::{
    session::{FAILED, GONE, Problem},
    stop::Stop,
};

/// For a server to answer at all.
pub const PATIENCE: Duration = Duration::from_secs(15);
/// For a connected server to go on.
pub const SILENCE: Duration = Duration::from_secs(60);

/// The way to a server, and its line in the list of connections. What goes through [`again`] belongs to the same line.
pub fn connect(host: &str, port: u16, stop: &Stop) -> Result<(TcpStream, Connection), Problem> {
    let line = ledger::connect(host, Purpose::RemoteFiles);
    let (send, result) = channel();
    let host = host.trim_start_matches('[').trim_end_matches(']').to_owned();
    // Neither finding the address nor connecting can be stopped, so nobody waits for the thread.
    let work = move || {
        let _ = send.send(connect_now(&host, port));
    };
    thread::Builder::new().name("connect".into()).spawn(work).map_err(|_| FAILED)?;
    loop {
        stop.check()?;
        match result.recv_timeout(Duration::from_millis(50)) {
            Ok(result) => return result.map(|stream| (stream, line)),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(FAILED),
        }
    }
}

fn connect_now(host: &str, port: u16) -> Result<TcpStream, Problem> {
    let mut problem = "unknown_host";
    for address in (host, port).to_socket_addrs().map_err(|_| problem)? {
        match again(address) {
            Ok(stream) => return stream.set_nodelay(true).map(|()| stream).map_err(|_| GONE),
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => problem = "refused",
            Err(_) => problem = GONE,
        }
    }
    Err(problem)
}

/// One more connection to a server that [`connect`] has already reached.
pub fn again(address: SocketAddr) -> std::io::Result<TcpStream> {
    let stream = TcpStream::connect_timeout(&address, PATIENCE)?;
    stream.set_read_timeout(Some(SILENCE))?;
    stream.set_write_timeout(Some(SILENCE))?;
    Ok(stream)
}
