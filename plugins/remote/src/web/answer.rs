//! What a web server answers.

use super::http::Call;
use crate::session::{DENIED, FAILED, FULL, GONE, NOT_FOUND, Problem};

const PIECE: usize = 64 * 1024;
/// Lists are read as a whole.
const LARGEST: usize = 64 << 20;

pub struct Answer {
    pub status: u16,
    call: Call,
}

impl Answer {
    pub fn new(call: Call) -> Result<Self, Problem> {
        Ok(Self { status: call.status().ok_or(GONE)?, call })
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.call.header(name)
    }

    pub fn headers(&self, name: &str) -> Vec<String> {
        self.call.headers(name)
    }

    pub fn is_fine(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// All of it. Nothing that needs this is large.
    pub fn text(mut self) -> Result<String, Problem> {
        let mut all = Vec::new();
        self.each(&mut |bytes| {
            all.extend(bytes);
            if all.len() > LARGEST { Err("too_many") } else { Ok(()) }
        })?;
        Ok(String::from_utf8_lossy(&all).into_owned())
    }

    pub fn each(&mut self, take: &mut dyn FnMut(&[u8]) -> Result<(), Problem>) -> Result<(), Problem> {
        let size = self.header("Content-Length").and_then(|size| size.parse::<u64>().ok());
        let mut read = 0;
        loop {
            self.call.read(PIECE)?;
            if self.call.buffer.is_empty() {
                // Windows does not say when the connection was cut off.
                return if size.is_none_or(|size| size == read) { Ok(()) } else { Err(GONE) };
            }
            read += self.call.buffer.len() as u64;
            take(&self.call.buffer)?;
        }
    }

    /// What a status that is not fine means.
    pub fn problem(&self) -> Problem {
        match self.status {
            401 => super::login::REFUSED,
            403 => DENIED,
            404 | 410 => NOT_FOUND,
            407 => "proxy",
            405 | 501 => "not_supported",
            // The address leads somewhere else. The password must not follow it.
            300..=399 => "moved",
            423 => "in_use",
            507 | 413 => FULL,
            429 | 502..505 => GONE,
            _ => FAILED,
        }
    }
}
