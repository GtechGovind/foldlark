//! As much of HTTP/1.1 (RFC 9112) as one page needs: one request for each connection.

use std::{
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    time::{Duration, Instant},
};

const LARGEST_HEAD: usize = 16 * 1024;
/// A whole head has to arrive in this time.
const HEAD_LIMIT: Duration = Duration::from_secs(10);
/// How long the other side may do nothing while a file is on its way.
pub const SILENCE: Duration = Duration::from_secs(30);
/// Sent with everything: nothing is kept, passed on or shown inside another page.
const ALWAYS: &str = "Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n\
     Cross-Origin-Resource-Policy: same-origin\r\nConnection: close\r\n";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Head {
    pub method: String,
    pub path: String,
    pub host: String,
    pub agent: String,
    pub range: Option<String>,
    pub length: Option<u64>,
    /// Our page says with it how much of a file has arrived before.
    pub offset: u64,
}

/// A connection whose head was read.
pub struct Talk {
    stream: TcpStream,
    pub head: Head,
    /// The start of the body, which came together with the head.
    early: Vec<u8>,
    left: u64,
}

impl Talk {
    /// `None` for anything that is not a proper request in good time. Such a guest gets no answer.
    pub fn read(mut stream: TcpStream) -> Option<Self> {
        let end = Instant::now() + HEAD_LIMIT;
        let mut bytes = Vec::new();
        let size = loop {
            if let Some(at) = bytes.windows(4).position(|four| four == b"\r\n\r\n") {
                break at;
            }
            if bytes.len() >= LARGEST_HEAD {
                return None;
            }
            let left = end.checked_duration_since(Instant::now()).filter(|left| !left.is_zero())?;
            stream.set_read_timeout(Some(left)).ok()?;
            let mut part = [0; 4096];
            match stream.read(&mut part).ok()? {
                0 => return None,
                got => bytes.extend(&part[..got]),
            }
        };
        let head = parse(std::str::from_utf8(&bytes[..size]).ok()?)?;
        stream.set_read_timeout(Some(SILENCE)).ok()?;
        stream.set_write_timeout(Some(SILENCE)).ok()?;
        let _ = stream.set_nodelay(true);
        Some(Self { stream, left: head.length.unwrap_or(0), head, early: bytes.split_off(size + 4) })
    }

    /// Another handle of the connection, to end it from outside.
    pub fn line(&self) -> Option<TcpStream> {
        self.stream.try_clone().ok()
    }

    /// Reads a whole small body.
    pub fn body(&mut self, most: u64) -> Option<Vec<u8>> {
        if self.left > most {
            return None;
        }
        let mut body = Vec::new();
        self.read_to_end(&mut body).ok()?;
        Some(body)
    }

    /// Sends the head of an answer with a body of `size` bytes. `more` are whole lines.
    pub fn start(&mut self, status: &str, more: &str, size: u64) -> io::Result<()> {
        let head = format!("HTTP/1.1 {status}\r\n{ALWAYS}{more}Content-Length: {size}\r\n\r\n");
        self.stream.write_all(head.as_bytes())
    }

    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.stream.write_all(bytes)
    }

    /// Sends a whole answer and ends the talk.
    pub fn answer(mut self, status: &str, more: &str, body: &[u8]) {
        let sent = self.start(status, more, body.len() as u64);
        let body = if self.head.method == "HEAD" { &[] } else { body };
        if sent.and_then(|()| self.write(body)).is_ok() {
            self.finish(Duration::from_secs(5));
        }
    }

    pub fn json(self, body: &serde_json::Value) {
        self.answer("200 OK", "Content-Type: application/json\r\n", body.to_string().as_bytes());
    }

    /// Waits until the other side has everything. Closing before that could cut the answer off.
    pub fn finish(mut self, limit: Duration) -> bool {
        if self.stream.shutdown(Shutdown::Write).is_err() {
            return false;
        }
        let end = Instant::now() + limit;
        let mut rest = [0; 4096];
        let _ = self.stream.set_read_timeout(Some(limit));
        while Instant::now() < end {
            match self.stream.read(&mut rest) {
                Ok(0) => return true,
                Ok(_) => {}
                Err(_) => return false,
            }
        }
        true
    }
}

/// Reads the body, and an error when the connection ends before it.
impl Read for Talk {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let room = buffer.len().min(usize::try_from(self.left).unwrap_or(usize::MAX));
        if room == 0 {
            return Ok(0);
        }
        let got = if self.early.is_empty() {
            self.stream.read(&mut buffer[..room])?
        } else {
            let count = room.min(self.early.len());
            buffer[..count].copy_from_slice(&self.early[..count]);
            self.early.drain(..count);
            count
        };
        if got == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.left -= got as u64;
        Ok(got)
    }
}

fn parse(head: &str) -> Option<Head> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, path, version) = (first.next()?, first.next()?, first.next()?);
    if first.next().is_some() || !version.starts_with("HTTP/1.") || !path.starts_with('/') {
        return None;
    }
    let mut head = Head { method: method.into(), path: path.into(), ..Head::default() };
    for line in lines {
        let (name, value) = line.split_once(':')?;
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "host" => head.host = value.into(),
            "user-agent" => head.agent = value.into(),
            "range" => head.range = Some(value.into()),
            "upload-offset" => head.offset = value.parse().ok()?,
            // Two different lengths are an old trick to hide a second request.
            "content-length" if head.length.is_some() => return None,
            "content-length" if value.bytes().all(|digit| digit.is_ascii_digit()) => {
                head.length = Some(value.parse().ok()?);
            }
            "content-length" | "transfer-encoding" => return None,
            _ => {}
        }
    }
    Some(head)
}

/// The part of a file that a browser asks for: its first byte and how many. `None` means all of it, and an
/// error that there is no such part.
pub fn part(range: Option<&str>, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some((first, last)) = range.and_then(|range| range.strip_prefix("bytes=")?.split_once('-')) else {
        return Ok(None);
    };
    let (start, end) = match (first.parse::<u64>(), last.parse::<u64>()) {
        (Ok(start), Ok(end)) if start <= end => (start, end.saturating_add(1).min(size)),
        (Ok(start), Err(_)) if last.is_empty() => (start, size),
        (Err(_), Ok(count)) if first.is_empty() => (size.saturating_sub(count), size),
        // Several parts at once, or no numbers. All of it is a right answer to that too.
        _ => return Ok(None),
    };
    if start < end { Ok(Some((start, end - start))) } else { Err(()) }
}

/// The line that makes a browser save a file under its name (RFC 6266).
pub fn save_as(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|sign| if matches!(sign, ' '..='~') && !r#""\%"#.contains(sign) { sign } else { '_' })
        .collect();
    let coded = name.bytes().fold(String::new(), |mut coded, byte| {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            coded.push(byte.into());
        } else {
            coded += &format!("%{byte:02X}");
        }
        coded
    });
    format!("Content-Disposition: attachment; filename=\"{plain}\"; filename*=UTF-8''{coded}\r\n")
}

#[cfg(test)]
#[path = "../../tests/unit/page/http.rs"]
mod tests;
