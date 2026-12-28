//! The connection for commands: one line each way.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream},
};

use backend_core::logs::ledger::Connection;

use crate::{
    net::again,
    session::{GONE, Problem},
};

/// A line or a whole answer that is longer is no FTP.
const LONGEST: u64 = 64 * 1024;

pub struct Control {
    input: BufReader<TcpStream>,
    output: TcpStream,
    peer: SocketAddr,
    /// In the list of connections. The contents count here too.
    pub line: Connection,
    /// Older servers know only the older way to open a connection for contents.
    is_old: bool,
    /// Where in a file the next contents begin.
    pub go_on_at: Option<u64>,
    pub is_broken: bool,
}

impl Control {
    pub fn new(stream: TcpStream, line: Connection) -> Result<Self, Problem> {
        let output = stream.try_clone().map_err(|_| GONE)?;
        let peer = stream.peer_addr().map_err(|_| GONE)?;
        Ok(Self { input: BufReader::new(stream), output, peer, line, is_old: false, go_on_at: None, is_broken: false })
    }

    /// Sends a command and gives the first answer to it.
    pub fn ask(&mut self, command: &str, rest: &[u8]) -> Result<(u16, String), Problem> {
        let (number, words) = self.ask_raw(command, rest)?;
        Ok((number, String::from_utf8_lossy(&words).into_owned()))
    }

    pub fn ask_raw(&mut self, command: &str, rest: &[u8]) -> Result<(u16, Vec<u8>), Problem> {
        if let Some(at) = self.go_on_at.take()
            && self.ask("REST", at.to_string().as_bytes())?.0 != 350
        {
            return Err("cannot_go_on");
        }
        let mut line = command.as_bytes().to_vec();
        if !rest.is_empty() {
            line.push(b' ');
            line.extend(rest);
        }
        line.extend(b"\r\n");
        self.output.write_all(&line).map_err(|_| GONE)?;
        self.line.sent(line.len() as u64);
        self.answer_raw()
    }

    pub fn answer(&mut self) -> Result<(u16, String), Problem> {
        let (number, words) = self.answer_raw()?;
        Ok((number, String::from_utf8_lossy(&words).into_owned()))
    }

    /// An answer of several lines begins with "123-" and ends with "123 ".
    fn answer_raw(&mut self) -> Result<(u16, Vec<u8>), Problem> {
        let mut all = Vec::new();
        let mut first = None;
        loop {
            let mut line = Vec::new();
            (&mut self.input).take(LONGEST).read_until(b'\n', &mut line).map_err(|_| GONE)?;
            self.line.received(line.len() as u64);
            if !line.ends_with(b"\n") || all.len() as u64 > LONGEST {
                return Err(GONE);
            }
            let number = line.get(..3).and_then(|digits| std::str::from_utf8(digits).ok()?.parse::<u16>().ok());
            let is_last = line.get(3) != Some(&b'-') && number.is_some();
            all.extend(line.get(4..).unwrap_or_default());
            let begun = first.or(number).ok_or(GONE)?;
            if is_last && number == Some(begun) {
                return Ok((begun, all));
            }
            first = Some(begun);
        }
    }

    /// Asks where to connect for contents.
    pub fn data_port(&mut self) -> Result<u16, Problem> {
        // "REST" belongs right before the command for the contents.
        let go_on_at = self.go_on_at.take();
        let port = self.ask_port();
        self.go_on_at = go_on_at;
        port
    }

    fn ask_port(&mut self) -> Result<u16, Problem> {
        if !self.is_old {
            // Such as "Entering Extended Passive Mode (|||6446|)".
            let (number, words) = self.ask("EPSV", b"")?;
            if number == 229 {
                let port = words.split_once('(').and_then(|(_, rest)| rest.split(rest.chars().next()?).nth(3));
                return port.and_then(|port| port.parse().ok()).ok_or(GONE);
            }
            self.is_old = true;
        }
        // Such as "Entering Passive Mode (192,168,0,1,25,46)". The address is not used.
        let (number, words) = self.ask("PASV", b"")?;
        let digits = words.split(|letter: char| !letter.is_ascii_digit()).filter(|part| !part.is_empty());
        let numbers: Vec<u16> = digits.filter_map(|part| part.parse().ok()).collect();
        match numbers[..] {
            [.., _, _, _, _, high @ 0..256, low @ 0..256] if number == 227 => Ok(high << 8 | low),
            _ => Err("not_supported"),
        }
    }

    /// Only ever to the server itself.
    pub fn connect(&self, port: u16) -> Result<TcpStream, Problem> {
        again(SocketAddr::new(self.peer.ip(), port)).map_err(|_| GONE)
    }
}
