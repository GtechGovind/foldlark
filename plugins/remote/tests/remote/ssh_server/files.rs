//! The files behind the small SSH server.

use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::atomic::Ordering::SeqCst,
};

use super::{
    State,
    wire::{Reader, text},
};
use crate::support::slow_down;

pub struct Files<'a> {
    state: &'a State,
    open: HashMap<u32, Open>,
    next: u32,
}

enum Open {
    File(File),
    /// Names that were not told yet.
    Folder(String, Vec<String>),
}

const FOLDER: u32 = 0o040_755;
const FILE: u32 = 0o100_644;
const LINK: u32 = 0o120_777;

fn status(id: u32, number: u32) -> Vec<u8> {
    [&[101], &id.to_be_bytes()[..], &number.to_be_bytes(), &text(b"words"), &text(b"")].concat()
}

impl<'a> Files<'a> {
    pub fn new(state: &'a State) -> Self {
        Self { state, open: HashMap::new(), next: 0 }
    }

    fn path(&self, name: &[u8]) -> (String, PathBuf) {
        let name = std::str::from_utf8(name).unwrap().trim_matches('/').to_owned();
        assert!(!name.split('/').any(|part| part == ".."), "{name}");
        let path = self.state.root.0.join(&name);
        (name, path)
    }

    fn look(&self, name: &str, follow: bool) -> Option<Vec<u8>> {
        let of = |size: u64, mode: u32| {
            let time = 1_704_164_645_u32.to_be_bytes();
            [&13_u32.to_be_bytes()[..], &size.to_be_bytes(), &mode.to_be_bytes(), &time, &time].concat()
        };
        let target = self.state.links.lock().unwrap().get(name).cloned();
        let name = match target {
            Some(_) if !follow => return Some(of(3, LINK)),
            Some(target) => target,
            None => name.to_owned(),
        };
        let look = self.state.root.0.join(name).metadata().ok()?;
        Some(if look.is_dir() { of(0, FOLDER) } else { of(look.len(), FILE) })
    }

    fn count(&self, bytes: usize) -> io::Result<()> {
        slow_down(self.state.is_slow.load(SeqCst));
        let left = self.state.cut_after.load(SeqCst);
        if left == u64::MAX {
            return Ok(());
        }
        let left = left.checked_sub(bytes as u64);
        self.state.cut_after.store(left.unwrap_or(u64::MAX), SeqCst);
        left.map(drop).ok_or_else(|| io::ErrorKind::ConnectionReset.into())
    }

    fn keep(&mut self, id: u32, open: Open) -> Vec<u8> {
        self.next += 1;
        self.open.insert(self.next, open);
        [&[102], &id.to_be_bytes()[..], &text(&self.next.to_be_bytes())].concat()
    }

    /// Answers one message.
    pub fn answer(&mut self, message: &[u8]) -> io::Result<Vec<u8>> {
        let (kind, mut body) = (message[0], Reader(&message[1..]));
        let id = body.number();
        if kind == 1 {
            let extra = [text(b"posix-rename@openssh.com"), text(b"1")].concat();
            return Ok([&[2], &3_u32.to_be_bytes()[..], &extra].concat());
        }
        let first = body.text();
        let handle = || u32::from_be_bytes(first.try_into().unwrap());
        let done = |result: io::Result<()>| match result {
            Ok(()) => status(id, 0),
            Err(error) if error.kind() == io::ErrorKind::NotFound => status(id, 2),
            Err(_) => status(id, 4),
        };
        Ok(match kind {
            3 => {
                let (how, (name, path)) = (body.number(), self.path(first));
                let target = self.state.links.lock().unwrap().get(&name).cloned();
                let path = target.map_or(path, |target| self.state.root.0.join(target));
                let is_new = how & 8 != 0;
                let file =
                    OpenOptions::new().read(true).write(is_new).create(is_new).truncate(how & 16 != 0).open(path);
                match file {
                    Ok(file) => self.keep(id, Open::File(file)),
                    Err(error) => done(Err(error)),
                }
            }
            4 => {
                self.open.remove(&handle()).unwrap();
                status(id, 0)
            }
            5 => {
                let (at, size) = (body.long(), body.number());
                let Some(Open::File(file)) = self.open.get_mut(&handle()) else { panic!("no file") };
                // Less than was asked for, as servers may.
                let mut bytes = vec![0; size.min(30_000) as usize];
                file.seek(SeekFrom::Start(at))?;
                let read = file.read(&mut bytes)?;
                self.state.starts.lock().unwrap().push(at);
                self.count(read)?;
                if read == 0 { status(id, 1) } else { [&[103], &id.to_be_bytes()[..], &text(&bytes[..read])].concat() }
            }
            6 => {
                let (at, bytes) = (body.long(), body.text());
                let Some(Open::File(file)) = self.open.get_mut(&handle()) else { panic!("no file") };
                file.seek(SeekFrom::Start(at))?;
                file.write_all(bytes)?;
                self.state.starts.lock().unwrap().push(at);
                self.count(bytes.len())?;
                status(id, 0)
            }
            7 | 17 => match self.look(&self.path(first).0, kind == 17) {
                Some(look) => [&[105], &id.to_be_bytes()[..], &look].concat(),
                None => status(id, 2),
            },
            9 => status(id, 0),
            11 => {
                let (name, path) = self.path(first);
                let Ok(items) = fs::read_dir(path) else { return Ok(status(id, 2)) };
                let mut names: Vec<_> = items.map(|item| item.unwrap().file_name().into_string().unwrap()).collect();
                let links = self.state.links.lock().unwrap();
                let split = |link: &str| {
                    link.rsplit_once('/').map_or((String::new(), link.to_owned()), |(a, b)| (a.into(), b.into()))
                };
                names.extend(
                    links.keys().map(|link| split(link)).filter(|(folder, _)| *folder == name).map(|(_, own)| own),
                );
                drop(links);
                names.extend([".".into(), "..".into()]);
                self.keep(id, Open::Folder(name, names))
            }
            12 => {
                let Some(Open::Folder(folder, names)) = self.open.get_mut(&handle()) else { panic!("no folder") };
                let some: Vec<_> = names.drain(..names.len().min(3)).collect();
                if some.is_empty() {
                    return Ok(status(id, 1));
                }
                let folder = folder.clone();
                let mut all = [&[104], &id.to_be_bytes()[..], &(some.len() as u32).to_be_bytes()].concat();
                for name in some {
                    let whole = format!("{folder}/{name}");
                    let look = if name.starts_with("..") { None } else { self.look(whole.trim_matches('/'), false) };
                    all.extend([text(name.as_bytes()), text(b"-"), look.unwrap_or_else(|| vec![0; 4])].concat());
                }
                all
            }
            13 => {
                let (name, path) = self.path(first);
                let was_link = self.state.links.lock().unwrap().remove(&name).is_some();
                if was_link { status(id, 0) } else { done(fs::remove_file(path)) }
            }
            14 => done(fs::create_dir(self.path(first).1)),
            15 => done(fs::remove_dir(self.path(first).1)),
            16 => {
                let name = if first == b"." { b"/home" } else { first };
                [&[104], &id.to_be_bytes()[..], &1_u32.to_be_bytes(), &text(name), &text(b"-"), &[0; 4]].concat()
            }
            18 => {
                let (from, to) = (self.path(first).1, self.path(body.text()).1);
                if to.exists() { status(id, 4) } else { done(fs::rename(from, to)) }
            }
            200 => {
                assert_eq!(first, b"posix-rename@openssh.com");
                done(fs::rename(self.path(body.text()).1, self.path(body.text()).1))
            }
            _ => status(id, 8),
        })
    }
}
