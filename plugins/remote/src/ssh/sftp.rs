//! The file protocol inside SSH, version 3, which every server speaks.

use std::{
    collections::HashMap,
    io::{self, Read, Write},
    time::{Duration, SystemTime},
};

use backend_core::{
    items::ItemKind,
    navigation::{from_name, to_name},
};
use plugin_api::remote::Entry;

use crate::session::{DENIED, EXISTS, FAILED, FULL, GONE, NOT_FOUND, Problem};

/// Every server takes this much at once.
const PIECE: u32 = 32 * 1024;
/// Pieces on their way at the same time. Otherwise a distant server would be slow.
const ON_THE_WAY: usize = 32;
/// A server may write the pieces in another order than we sent them.
pub const UNSURE: u64 = PIECE as u64 * ON_THE_WAY as u64;
/// More in one message makes no sense.
const LARGEST: u32 = 1 << 20;

mod kinds {
    pub const INIT: u8 = 1;
    pub const VERSION: u8 = 2;
    pub const OPEN: u8 = 3;
    pub const CLOSE: u8 = 4;
    pub const READ: u8 = 5;
    pub const WRITE: u8 = 6;
    pub const LSTAT: u8 = 7;
    pub const SETSTAT: u8 = 9;
    pub const OPENDIR: u8 = 11;
    pub const READDIR: u8 = 12;
    pub const REMOVE: u8 = 13;
    pub const MKDIR: u8 = 14;
    pub const RMDIR: u8 = 15;
    pub const REALPATH: u8 = 16;
    pub const STAT: u8 = 17;
    pub const RENAME: u8 = 18;
    pub const STATUS: u8 = 101;
    pub const HANDLE: u8 = 102;
    pub const DATA: u8 = 103;
    pub const NAME: u8 = 104;
    pub const ATTRS: u8 = 105;
    pub const EXTENDED: u8 = 200;
}

const OPEN_READ: u32 = 1;
const OPEN_WRITE: u32 = 2;
const OPEN_CREATE: u32 = 8;
const OPEN_EMPTY: u32 = 16;

const END: u32 = 1;

pub struct Sftp<R, W> {
    input: R,
    output: W,
    next: u32,
    /// The server can replace a file in one step.
    can_replace: bool,
}

/// How the server says an item looks.
#[derive(Clone, Copy, Debug, Default)]
struct Look {
    size: u64,
    mode: Option<u32>,
    modified: Option<u32>,
}

impl Look {
    fn is(&self, kind: u32) -> bool {
        self.mode.is_some_and(|mode| mode & 0o170_000 == kind)
    }

    fn entry(&self, name: String, is_link: bool) -> Entry {
        let kind = if self.is(0o040_000) { ItemKind::Folder } else { ItemKind::File };
        Entry {
            name,
            kind,
            size: if kind == ItemKind::Folder { 0 } else { self.size },
            modified: self.modified.map(|seconds| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds.into())),
            is_link,
            mode: self.mode.map(|mode| mode & 0o7777),
        }
    }
}

impl<R: Read, W: Write> Sftp<R, W> {
    pub fn start(input: R, output: W) -> Result<Self, Problem> {
        let mut sftp = Self { input, output, next: 0, can_replace: false };
        sftp.write_message(kinds::INIT, &3_u32.to_be_bytes())?;
        let (kind, body) = sftp.read_message()?;
        if kind != kinds::VERSION {
            return Err("other_protocol");
        }
        let mut body = Body(&body);
        body.number()?;
        while !body.0.is_empty() {
            let (name, version) = (body.text()?, body.text()?);
            sftp.can_replace |= name == b"posix-rename@openssh.com" && version == b"1";
        }
        Ok(sftp)
    }

    /// The path that the server uses for `path`.
    pub fn real(&mut self, path: &str) -> Result<String, Problem> {
        let raw = if path.is_empty() { b".".to_vec() } else { raw(path) };
        let answer = self.ask(kinds::REALPATH, |body| body.text(&raw))?;
        let mut body = answer.expect(kinds::NAME)?;
        if body.number()? == 0 {
            return Err(FAILED);
        }
        let names = body.text()?.split(|byte| *byte == b'/').filter(|name| !name.is_empty());
        Ok(names.map(to_name).collect::<Vec<_>>().join("/"))
    }

    pub fn list(&mut self, folder: &str, found: &mut dyn FnMut(Vec<Entry>)) -> Result<(), Problem> {
        let handle = self.ask(kinds::OPENDIR, |body| body.text(&raw(folder)))?.handle()?;
        let result = self.list_open(folder, &handle, found);
        self.close(&handle, result)
    }

    fn list_open(&mut self, folder: &str, handle: &[u8], found: &mut dyn FnMut(Vec<Entry>)) -> Result<(), Problem> {
        loop {
            let answer = self.ask(kinds::READDIR, |body| body.text(handle))?;
            if answer.status()? == Some(END) {
                return Ok(());
            }
            let mut body = answer.expect(kinds::NAME)?;
            let mut entries = Vec::new();
            for _ in 0..body.number()? {
                let (name, _, look) = (body.text()?, body.text()?, body.look()?);
                // A name with a slash would lead somewhere else.
                if matches!(name, b"" | b"." | b"..") || name.contains(&b'/') || name.contains(&0) {
                    continue;
                }
                entries.push((to_name(name), look));
            }
            let mut shown = Vec::with_capacity(entries.len());
            for (name, look) in entries {
                let is_link = look.is(0o120_000);
                // What it points to. One that points nowhere stays as it is.
                let target = if is_link { self.stat(kinds::STAT, &crate::session::join(folder, &name))? } else { None };
                shown.push(target.unwrap_or(look).entry(name, is_link));
            }
            found(shown);
        }
    }

    pub fn look(&mut self, path: &str) -> Result<Option<Entry>, Problem> {
        let Some(own) = self.stat(kinds::LSTAT, path)? else { return Ok(None) };
        let is_link = own.is(0o120_000);
        let target = if is_link { self.stat(kinds::STAT, path)? } else { None };
        Ok(Some(target.unwrap_or(own).entry(crate::session::split(path).1.to_owned(), is_link)))
    }

    fn stat(&mut self, how: u8, path: &str) -> Result<Option<Look>, Problem> {
        let answer = self.ask(how, |body| body.text(&raw(path)))?;
        match answer.status() {
            Err(NOT_FOUND) => Ok(None),
            Err(problem) => Err(problem),
            Ok(_) => Ok(Some(answer.expect(kinds::ATTRS)?.look()?)),
        }
    }

    pub fn new_folder(&mut self, path: &str) -> Result<(), Problem> {
        let result = self.ask(kinds::MKDIR, |body| {
            body.text(&raw(path));
            body.number(0);
        });
        // Version 3 has no number for "is there already".
        match result?.done() {
            Err(FAILED) if self.look(path)?.is_some() => Err(EXISTS),
            other => other,
        }
    }

    pub fn remove(&mut self, path: &str, kind: ItemKind) -> Result<(), Problem> {
        // A link to a folder is itself no folder.
        let is_folder = kind == ItemKind::Folder && self.stat(kinds::LSTAT, path)?.is_some_and(|own| own.is(0o040_000));
        let how = if is_folder { kinds::RMDIR } else { kinds::REMOVE };
        self.ask(how, |body| body.text(&raw(path)))?.done()
    }

    pub fn rename(&mut self, from: &str, to: &str, replace: bool) -> Result<(), Problem> {
        if replace && self.can_replace {
            return self
                .ask(kinds::EXTENDED, |body| {
                    body.text(b"posix-rename@openssh.com");
                    body.text(&raw(from));
                    body.text(&raw(to));
                })?
                .done();
        }
        if self.stat(kinds::LSTAT, to)?.is_some() {
            if !replace {
                return Err(EXISTS);
            }
            self.remove(to, ItemKind::File)?;
        }
        self.ask(kinds::RENAME, |body| {
            body.text(&raw(from));
            body.text(&raw(to));
        })?
        .done()
    }

    pub fn set_modified(&mut self, path: &str, seconds: u32) -> Result<(), Problem> {
        self.ask(kinds::SETSTAT, |body| {
            body.text(&raw(path));
            // Only the two times.
            body.number(8);
            body.number(seconds);
            body.number(seconds);
        })?
        .done()
    }

    fn open(&mut self, path: &str, how: u32) -> Result<Vec<u8>, Problem> {
        self.ask(kinds::OPEN, |body| {
            body.text(&raw(path));
            body.number(how);
            body.number(0);
        })?
        .handle()
    }

    /// Keeps the first problem.
    fn close(&mut self, handle: &[u8], result: Result<(), Problem>) -> Result<(), Problem> {
        if result == Err(GONE) {
            return result;
        }
        let closed = self.ask(kinds::CLOSE, |body| body.text(handle)).and_then(|answer| answer.done());
        result.and(closed)
    }

    pub fn read(
        &mut self,
        path: &str,
        from: u64,
        take: &mut dyn FnMut(&[u8]) -> Result<(), Problem>,
    ) -> Result<(), Problem> {
        let handle = self.open(path, OPEN_READ)?;
        let result = self.read_open(&handle, from, take);
        self.close(&handle, result)
    }

    /// Answers may come in any order and with less than was asked for.
    fn read_open(
        &mut self,
        handle: &[u8],
        from: u64,
        take: &mut dyn FnMut(&[u8]) -> Result<(), Problem>,
    ) -> Result<(), Problem> {
        let mut asked: HashMap<u32, (u64, u32)> = HashMap::new();
        let mut early: HashMap<u64, Vec<u8>> = HashMap::new();
        let (mut done, mut next, mut end) = (from, from, u64::MAX);
        let mut result = Ok(());
        loop {
            while result.is_ok() && next < end && asked.len() + early.len() < ON_THE_WAY {
                let id = self.ask_piece(handle, next, PIECE)?;
                asked.insert(id, (next, PIECE));
                next += u64::from(PIECE);
            }
            // After a problem, answers that are on their way must still be read.
            if asked.is_empty() {
                return result;
            }
            let answer = self.answer()?;
            let (at, size) = asked.remove(&answer.id).ok_or(FAILED)?;
            match answer.status() {
                Ok(Some(END)) => {
                    end = end.min(at);
                    continue;
                }
                Ok(_) => {}
                Err(problem) => {
                    result = result.and(Err(problem));
                    continue;
                }
            }
            let bytes = answer.expect(kinds::DATA)?.text()?.to_vec();
            if bytes.is_empty() || bytes.len() > size as usize {
                return Err(GONE);
            }
            let missing = size - bytes.len() as u32;
            if missing > 0 && result.is_ok() {
                let after = at + bytes.len() as u64;
                asked.insert(self.ask_piece(handle, after, missing)?, (after, missing));
            }
            early.insert(at, bytes);
            while let Some(bytes) = early.remove(&done) {
                done += bytes.len() as u64;
                result = result.and_then(|()| take(&bytes));
            }
        }
    }

    fn ask_piece(&mut self, handle: &[u8], at: u64, size: u32) -> Result<u32, Problem> {
        self.send(kinds::READ, |body| {
            body.text(handle);
            body.long(at);
            body.number(size);
        })
    }

    pub fn write(&mut self, path: &str, from: u64, input: &mut dyn Read) -> Result<(), Problem> {
        let how = OPEN_WRITE | OPEN_CREATE | if from == 0 { OPEN_EMPTY } else { 0 };
        let handle = self.open(path, how)?;
        let result = self.write_open(&handle, from, input);
        self.close(&handle, result)
    }

    fn write_open(&mut self, handle: &[u8], mut at: u64, input: &mut dyn Read) -> Result<(), Problem> {
        let mut piece = vec![0; PIECE as usize];
        let (mut waiting, mut is_end) = (0, false);
        let mut result = Ok(());
        loop {
            while result.is_ok() && !is_end && waiting < ON_THE_WAY {
                match read_full(input, &mut piece) {
                    Ok(0) => is_end = true,
                    Ok(size) => {
                        self.send(kinds::WRITE, |body| {
                            body.text(handle);
                            body.long(at);
                            body.text(&piece[..size]);
                        })?;
                        at += size as u64;
                        waiting += 1;
                    }
                    Err(error) => result = Err(crate::here::problem(&error)),
                }
            }
            if waiting == 0 {
                return result;
            }
            result = result.and(self.answer()?.done());
            waiting -= 1;
        }
    }

    fn ask(&mut self, kind: u8, fill: impl FnOnce(&mut Fill)) -> Result<Answered, Problem> {
        let id = self.send(kind, fill)?;
        let answer = self.answer()?;
        // Only one question is open here.
        if answer.id == id { Ok(answer) } else { Err(GONE) }
    }

    fn send(&mut self, kind: u8, fill: impl FnOnce(&mut Fill)) -> Result<u32, Problem> {
        self.next = self.next.wrapping_add(1);
        let mut body = Fill(self.next.to_be_bytes().to_vec());
        fill(&mut body);
        self.write_message(kind, &body.0)?;
        Ok(self.next)
    }

    fn answer(&mut self) -> Result<Answered, Problem> {
        let (kind, body) = self.read_message()?;
        let id = Body(&body).number()?;
        Ok(Answered { kind, id, body })
    }

    fn write_message(&mut self, kind: u8, body: &[u8]) -> Result<(), Problem> {
        let mut message = (body.len() as u32 + 1).to_be_bytes().to_vec();
        message.push(kind);
        message.extend(body);
        self.output.write_all(&message).and_then(|()| self.output.flush()).map_err(|_| GONE)
    }

    fn read_message(&mut self) -> Result<(u8, Vec<u8>), Problem> {
        let mut head = [0; 5];
        self.input.read_exact(&mut head).map_err(|_| GONE)?;
        let [a, b, c, d, kind] = head;
        let size = u32::from_be_bytes([a, b, c, d]);
        if !(1..=LARGEST).contains(&size) {
            return Err(GONE);
        }
        let mut body = vec![0; size as usize - 1];
        self.input.read_exact(&mut body).map_err(|_| GONE)?;
        Ok((kind, body))
    }
}

struct Answered {
    kind: u8,
    id: u32,
    body: Vec<u8>,
}

impl Answered {
    /// `None` when this is no status at all.
    fn status(&self) -> Result<Option<u32>, Problem> {
        if self.kind != kinds::STATUS {
            return Ok(None);
        }
        let mut body = Body(&self.body);
        body.number()?;
        let number = body.number()?;
        let words = body.text().unwrap_or_default().to_ascii_lowercase();
        let says = |part: &str| String::from_utf8_lossy(&words).contains(part);
        match number {
            0 | END => Ok(Some(number)),
            2 => Err(NOT_FOUND),
            3 => Err(DENIED),
            6 | 7 => Err(GONE),
            8 => Err("not_supported"),
            _ if says("no space") || says("quota") => Err(FULL),
            _ => Err(FAILED),
        }
    }

    fn done(&self) -> Result<(), Problem> {
        if self.status()? == Some(0) { Ok(()) } else { Err(FAILED) }
    }

    fn expect(&self, kind: u8) -> Result<Body<'_>, Problem> {
        self.status()?;
        if self.kind != kind {
            return Err(FAILED);
        }
        let mut body = Body(&self.body);
        body.number()?;
        Ok(body)
    }

    fn handle(&self) -> Result<Vec<u8>, Problem> {
        Ok(self.expect(kinds::HANDLE)?.text()?.to_vec())
    }
}

struct Fill(Vec<u8>);

impl Fill {
    fn number(&mut self, number: u32) {
        self.0.extend(number.to_be_bytes());
    }

    fn long(&mut self, number: u64) {
        self.0.extend(number.to_be_bytes());
    }

    fn text(&mut self, text: &[u8]) {
        self.number(text.len() as u32);
        self.0.extend(text);
    }
}

/// What is left to read of a message. Nothing in it is trusted.
struct Body<'a>(&'a [u8]);

impl<'a> Body<'a> {
    fn take(&mut self, size: usize) -> Result<&'a [u8], Problem> {
        let (taken, rest) = self.0.split_at_checked(size).ok_or(GONE)?;
        self.0 = rest;
        Ok(taken)
    }

    fn number(&mut self) -> Result<u32, Problem> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().map_err(|_| GONE)?))
    }

    fn text(&mut self) -> Result<&'a [u8], Problem> {
        let size = self.number()? as usize;
        self.take(size)
    }

    fn look(&mut self) -> Result<Look, Problem> {
        let flags = self.number()?;
        let mut look = Look::default();
        if flags & 1 != 0 {
            look.size = u64::from_be_bytes(self.take(8)?.try_into().map_err(|_| GONE)?);
        }
        if flags & 2 != 0 {
            self.take(8)?;
        }
        if flags & 4 != 0 {
            look.mode = Some(self.number()?);
        }
        if flags & 8 != 0 {
            self.number()?;
            look.modified = Some(self.number()?);
        }
        if flags & 0x8000_0000 != 0 {
            for _ in 0..self.number()? {
                self.text()?;
                self.text()?;
            }
        }
        Ok(look)
    }
}

/// The path as the server knows it.
fn raw(path: &str) -> Vec<u8> {
    let mut raw = b"/".to_vec();
    raw.extend(from_name(path));
    raw
}

/// Fills the piece as far as there is something.
pub fn read_full(input: &mut dyn Read, piece: &mut [u8]) -> io::Result<usize> {
    let mut size = 0;
    while size < piece.len() {
        match input.read(&mut piece[size..])? {
            0 => break,
            read => size += read,
        }
    }
    Ok(size)
}
