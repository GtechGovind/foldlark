//! Every connection the app or a plugin makes: when, with whom, what for, and how much went each way.
//!
//! Other than in the log, names of computers are in here, so it is a file of its own that only the settings show.
//! Several programs add to it at the same time. Each line is written with one call, so they never mix.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::{Job, events};

const FILE: &str = "connections.jsonl";
/// The lines before those in [`FILE`].
const OLDER: &str = "connections.1.jsonl";
/// Then a new file begins. That is some ten thousand connections in each.
const MOST_BYTES: u64 = 2 * 1024 * 1024;

static LEDGER: OnceLock<Ledger> = OnceLock::new();
static NEXT: AtomicU64 = AtomicU64::new(0);

/// What a connection is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    /// Files on a server that the user added.
    RemoteFiles,
    /// Files to or from a device near by.
    Sharing,
    /// Looking which devices are near.
    Nearby,
    /// Looking for a new version of the app, or getting it.
    Update,
    /// Of a newer version of the app.
    #[serde(other)]
    Other,
}

/// One connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub begun: SystemTime,
    /// The program that made it, such as "app" or "sharing".
    pub program: String,
    /// The computer at the other end.
    pub with: String,
    pub purpose: Purpose,
    pub sent: u64,
    pub received: u64,
    /// It goes on, or its program ended without a word.
    pub is_open: bool,
}

/// A line of the file. The second one holds no name, so nothing comes back when the list was cleared in between.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Written {
    Begun { id: String, at: u64, program: String, with: String, purpose: Purpose },
    Ended { id: String, sent: u64, received: u64 },
}

/// The list in one data folder.
#[derive(Clone, Debug)]
pub struct Ledger {
    folder: PathBuf,
    program: String,
}

/// A connection that goes on. Dropping it writes how much went each way.
#[derive(Debug)]
pub struct Connection {
    ledger: Option<Ledger>,
    id: String,
    sent: AtomicU64,
    received: AtomicU64,
}

/// Lists the connections of this program, such as "app" or "sharing", in the data folder. Call it at the start.
pub fn keep(folder: &Path, program: &str) {
    // The first folder stays.
    let _ = LEDGER.set(Ledger::new(folder, program));
}

/// Adds a line for a connection that is about to be made. Call it right before connecting, away from the window.
///
/// `with` is the name or address of the computer at the other end, never a path or an account.
pub fn connect(with: &str, purpose: Purpose) -> Connection {
    match LEDGER.get() {
        Some(ledger) => ledger.connect(with, purpose),
        // Only in tests, which connect to nothing but this PC.
        None => Connection { ledger: None, id: String::new(), sent: AtomicU64::new(0), received: AtomicU64::new(0) },
    }
}

impl Ledger {
    pub fn new(folder: &Path, program: &str) -> Self {
        Self { folder: folder.into(), program: program.into() }
    }

    /// See [`connect`].
    pub fn connect(&self, with: &str, purpose: Purpose) -> Connection {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        // The time as well, because Windows gives numbers of programs out again.
        let id = format!("{:x}-{at:x}-{:x}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        self.write(&Written::Begun {
            id: id.clone(),
            at,
            program: self.program.clone(),
            with: with.to_owned(),
            purpose,
        });
        Connection { ledger: Some(self.clone()), id, sent: AtomicU64::new(0), received: AtomicU64::new(0) }
    }

    /// All connections in the list, the newest first.
    pub fn read(&self) -> io::Result<Vec<Entry>> {
        let mut entries: Vec<(String, Entry)> = Vec::new();
        for name in [OLDER, FILE] {
            let file = match File::open(self.folder.join(name)) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                file => file?,
            };
            for line in BufReader::new(file).split(b'\n') {
                // A line that was cut off by a full disk says nothing.
                let Ok(line) = serde_json::from_slice(&line?) else { continue };
                match line {
                    Written::Begun { id, at, program, with, purpose } => {
                        let begun = UNIX_EPOCH + std::time::Duration::from_millis(at);
                        let entry = Entry { begun, program, with, purpose, sent: 0, received: 0, is_open: true };
                        entries.push((id, entry));
                    }
                    Written::Ended { id, sent, received } => {
                        // Most end soon after they began.
                        if let Some((_, entry)) = entries.iter_mut().rev().find(|(own, _)| *own == id) {
                            (entry.sent, entry.received, entry.is_open) = (sent, received, false);
                        }
                    }
                }
            }
        }
        entries.sort_by_key(|(_, entry)| std::cmp::Reverse(entry.begun));
        Ok(entries.into_iter().map(|(_, entry)| entry).collect())
    }

    /// Removes the list from the disk.
    pub fn clear(&self) -> io::Result<()> {
        for name in [OLDER, FILE] {
            let path = self.folder.join(name);
            // First empty, because another program may hold the file open and keep it from going.
            match OpenOptions::new().write(true).truncate(true).open(&path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                file => drop(file?),
            }
            // An empty file says nothing either.
            let _ = fs::remove_file(path);
        }
        Ok(())
    }

    fn write(&self, line: &Written) {
        let job = Job::start(events::LEDGER_WRITE);
        match self.append(line) {
            Ok(()) => job.done(None),
            Err(error) => job.failed(match error.kind() {
                io::ErrorKind::PermissionDenied => "access_denied",
                io::ErrorKind::StorageFull => "disk_full",
                _ => "failed",
            }),
        }
    }

    fn append(&self, line: &Written) -> io::Result<()> {
        let mut bytes = serde_json::to_vec(line)?;
        bytes.push(b'\n');
        fs::create_dir_all(&self.folder)?;
        let path = self.folder.join(FILE);
        if fs::metadata(&path).is_ok_and(|file| file.len() > MOST_BYTES) {
            // When another program did it at this moment, this one adds to the new file.
            let _ = fs::rename(&path, self.folder.join(OLDER));
        }
        OpenOptions::new().create(true).append(true).open(path)?.write_all(&bytes)
    }
}

impl Connection {
    pub fn sent(&self, bytes: u64) {
        self.sent.fetch_add(bytes, Ordering::Relaxed);
    }

    pub fn received(&self, bytes: u64) {
        self.received.fetch_add(bytes, Ordering::Relaxed);
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if let Some(ledger) = &self.ledger {
            let (sent, received) = (self.sent.load(Ordering::Relaxed), self.received.load(Ordering::Relaxed));
            ledger.write(&Written::Ended { id: std::mem::take(&mut self.id), sent, received });
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/logs/ledger.rs"]
mod tests;
