//! FTP, which sends everything in the open. The app says so before it is used.
//!
//! Windows has a client of its own in WinINet, but that one keeps passwords in its cache, asks through Internet
//! Explorer's settings and cannot go on with an upload. So this speaks the few commands itself.

mod control;
mod listing;

use std::{
    io::{Read, Write},
    net::{Shutdown, TcpStream},
    sync::{Arc, Mutex, PoisonError},
};

use backend_core::{
    items::ItemKind,
    navigation::{from_name, to_name},
    settings::Server,
};
use backend_system::security::secrets;
use plugin_api::remote::{
    Entry,
    codes::{NEEDS_PASSWORD, WRONG_PASSWORD},
};

use crate::{
    session::{BAD_NAME, DENIED, EXISTS, FAILED, FULL, GONE, NOT_FOUND, Problem, Sending, Session, split},
    ssh::read_full,
    stop::Stop,
    time::{compact, seconds_now},
};
use control::Control;

const PIECE: usize = 64 * 1024;
/// A listing is kept as a whole. Nobody has a million files in one folder.
const LARGEST_LIST: u64 = 256 << 20;

pub struct Ftp {
    control: Control,
    /// Every open connection, to close them from another thread.
    open: Arc<Mutex<Vec<TcpStream>>>,
    has_lists: bool,
    has_dates: bool,
}

impl Ftp {
    pub fn open(server: &Server, stop: &Stop) -> Result<Self, Problem> {
        let (user, secret) = if server.user.is_empty() {
            ("anonymous", "anonymous@".to_owned())
        } else {
            (&*server.user, secrets::read(&server.secret()).ok().flatten().ok_or(NEEDS_PASSWORD)?)
        };
        let (stream, line) = crate::net::connect(&server.host, server.port(), stop)?;
        let open = Arc::new(Mutex::new(vec![stream.try_clone().map_err(|_| GONE)?]));
        let _during = stop.during(aborter(&open));
        let mut ftp =
            Self { control: Control::new(stream, line)?, open: open.clone(), has_lists: false, has_dates: false };
        if ftp.control.answer()?.0 != 220 {
            return Err("refused");
        }
        let mut number = ftp.control.ask("USER", user.as_bytes())?.0;
        if number == 331 {
            number = ftp.control.ask("PASS", secret.as_bytes())?.0;
        }
        match number {
            200..300 => {}
            // It wants an encrypted connection.
            400..500 | 534 => return Err("refused"),
            _ => return Err(WRONG_PASSWORD),
        }
        let features = ftp.control.ask("FEAT", b"")?.1.to_uppercase();
        ftp.has_lists = features.contains("MLST") || features.contains("MLSD");
        ftp.has_dates = features.contains("MFMT");
        // An older server does not know this and has nothing else to offer.
        let _ = ftp.control.ask("OPTS", b"UTF8 ON")?;
        expect(ftp.control.ask("TYPE", b"I")?)?;
        Ok(ftp)
    }

    /// Opens a connection for contents. The server says only on which port, so it cannot send us anywhere else.
    fn data(&mut self, command: &str, path: &[u8]) -> Result<Data, Problem> {
        let stream = self.control.data_port().and_then(|port| self.control.connect(port))?;
        self.lock().push(stream.try_clone().map_err(|_| GONE)?);
        let data = Data { stream, open: self.open.clone() };
        expect(self.control.ask(command, path)?)?;
        Ok(data)
    }

    /// After the contents, the server says whether all of it was fine.
    fn finish(&mut self, data: Data) -> Result<(), Problem> {
        drop(data);
        expect(self.control.answer()?)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<TcpStream>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Everything in a folder, also of a server without modern lists.
    fn entries(&mut self, folder: &str) -> Result<Vec<Entry>, Problem> {
        let mut text = Vec::new();
        let path = raw(folder)?;
        let data = if self.has_lists {
            self.data("MLSD", &path)?
        } else {
            // Some servers take a name after LIST for an option.
            expect(self.control.ask("CWD", &path)?)?;
            self.data("LIST", b"")?
        };
        (&data.stream).take(LARGEST_LIST).read_to_end(&mut text).map_err(|_| GONE)?;
        self.control.line.received(text.len() as u64);
        self.finish(data)?;
        let lines = text.split(|byte| *byte == b'\n').map(|line| line.strip_suffix(b"\r").unwrap_or(line));
        let now = seconds_now();
        let read = |line| if self.has_lists { listing::fact_line(line) } else { listing::old_line(line, now) };
        Ok(lines.filter_map(read).collect())
    }

    fn command(&mut self, command: &str, path: &str) -> Result<(), Problem> {
        let answer = self.control.ask(command, &raw(path)?)?;
        expect(answer)
    }
}

/// One connection for contents. It is closed at the end, which tells the server that this was all.
struct Data {
    stream: TcpStream,
    open: Arc<Mutex<Vec<TcpStream>>>,
}

impl Drop for Data {
    fn drop(&mut self) {
        // Only closing its half says "this was all" instead of "something broke".
        let _ = self.stream.shutdown(Shutdown::Write);
        // The first one is where commands go.
        self.open.lock().unwrap_or_else(PoisonError::into_inner).truncate(1);
    }
}

fn aborter(open: &Arc<Mutex<Vec<TcpStream>>>) -> Box<dyn Fn() + Send> {
    let open = open.clone();
    Box::new(move || {
        for stream in open.lock().unwrap_or_else(PoisonError::into_inner).iter() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    })
}

/// What an answer means. Servers use one number for many reasons, so the words are looked at too.
fn expect((number, words): (u16, String)) -> Result<(), Problem> {
    let words = words.to_lowercase();
    let says = |parts: &[&str]| parts.iter().any(|part| words.contains(part));
    Err(match number {
        100..400 => return Ok(()),
        421 | 425 | 426 => GONE,
        452 | 552 => FULL,
        553 => DENIED,
        _ if says(&["exist"]) && !says(&["not exist", "n't exist"]) => EXISTS,
        _ if says(&["denied", "permission", "not allowed"]) => DENIED,
        550 | 450 if says(&["no such", "not found", "not exist", "n't exist", "cannot find"]) => NOT_FOUND,
        532 => DENIED,
        500..505 => "not_supported",
        _ => FAILED,
    })
}

fn raw(path: &str) -> Result<Vec<u8>, Problem> {
    let mut raw = b"/".to_vec();
    raw.extend(from_name(path));
    // A new line would begin another command.
    if raw.iter().any(|byte| matches!(byte, b'\r' | b'\n' | 0)) { Err(BAD_NAME) } else { Ok(raw) }
}

impl Session for Ftp {
    fn start(&mut self) -> Result<String, Problem> {
        let (number, words) = self.control.ask_raw("PWD", b"")?;
        expect((number, String::new()))?;
        // In quotes, with a quote inside written twice.
        let quoted = words.splitn(2, |byte| *byte == b'"').nth(1).unwrap_or_default();
        let end = quoted.iter().rposition(|byte| *byte == b'"').unwrap_or_default();
        let names = quoted[..end].split(|byte| *byte == b'/').filter(|name| !name.is_empty());
        Ok(names.map(|name| to_name(name).replace("\"\"", "\"")).collect::<Vec<_>>().join("/"))
    }

    fn is_alive(&mut self) -> bool {
        self.control.ask("NOOP", b"").is_ok_and(|answer| answer.0 < 400)
    }

    fn list(&mut self, folder: &str, found: &mut dyn FnMut(Vec<Entry>)) -> Result<(), Problem> {
        found(self.entries(folder)?);
        Ok(())
    }

    fn look(&mut self, path: &str) -> Result<Option<Entry>, Problem> {
        if path.is_empty() {
            return Ok(Some(Entry {
                name: String::new(),
                kind: ItemKind::Folder,
                size: 0,
                modified: None,
                is_link: false,
                mode: None,
            }));
        }
        let (folder, name) = split(path);
        // Asking for the folder works with every server. One that is not there has nothing inside.
        match self.entries(folder) {
            Ok(entries) => Ok(entries.into_iter().find(|entry| entry.name == name)),
            Err(NOT_FOUND) => Ok(None),
            Err(problem) => Err(problem),
        }
    }

    fn new_folder(&mut self, path: &str) -> Result<(), Problem> {
        match self.command("MKD", path) {
            Err(problem) if problem != GONE && self.look(path)?.is_some() => Err(EXISTS),
            other => other,
        }
    }

    fn remove(&mut self, path: &str, kind: ItemKind) -> Result<(), Problem> {
        self.command(if kind == ItemKind::Folder { "RMD" } else { "DELE" }, path)
    }

    fn rename(&mut self, from: &str, to: &str, _: ItemKind, replace: bool) -> Result<(), Problem> {
        // Many servers replace without a word.
        if self.look(to)?.is_some() {
            if !replace {
                return Err(EXISTS);
            }
            self.command("DELE", to)?;
        }
        self.command("RNFR", from)?;
        self.command("RNTO", to)
    }

    fn sending(&self) -> Sending {
        Sending::GoesOn { unsure: 0 }
    }

    fn read(
        &mut self,
        path: &str,
        from: u64,
        take: &mut dyn FnMut(&[u8]) -> Result<(), Problem>,
    ) -> Result<(), Problem> {
        let path = raw(path)?;
        if from > 0 {
            self.control.go_on_at = Some(from);
        }
        let data = self.data("RETR", &path)?;
        let mut piece = vec![0; PIECE];
        loop {
            match (&data.stream).read(&mut piece).map_err(|_| GONE)? {
                0 => return self.finish(data),
                size => {
                    self.control.line.received(size as u64);
                    if let Err(problem) = take(&piece[..size]) {
                        self.control.is_broken = true;
                        return Err(problem);
                    }
                }
            }
        }
    }

    fn write(&mut self, path: &str, from: u64, _: u64, input: &mut dyn Read) -> Result<(), Problem> {
        let data = self.data(if from > 0 { "APPE" } else { "STOR" }, &raw(path)?)?;
        let mut piece = vec![0; PIECE];
        loop {
            match read_full(input, &mut piece) {
                Ok(0) => return self.finish(data),
                Ok(size) if (&data.stream).write_all(&piece[..size]).is_ok() => self.control.line.sent(size as u64),
                Ok(_) => {
                    // The server closed it and says why, such as a full disk.
                    return self.finish(data).and(Err(GONE));
                }
                Err(error) => {
                    self.control.is_broken = true;
                    return Err(crate::here::problem(&error));
                }
            }
        }
    }

    fn set_modified(&mut self, path: &str, seconds: u64) {
        if self.has_dates
            && let Ok(path) = raw(path)
        {
            let _ = self.control.ask("MFMT", &[compact(seconds).as_bytes(), b" ", &path].concat());
        }
    }

    fn is_usable(&self) -> bool {
        !self.control.is_broken
    }

    fn aborter(&self) -> Box<dyn Fn() + Send> {
        aborter(&self.open)
    }
}
