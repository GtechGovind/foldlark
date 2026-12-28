//! A small SSH server, so that Windows' real `ssh.exe` has somebody to talk to. It knows one way for everything and
//! only what our tests need.

mod files;
mod secret;
mod wire;

use std::{
    collections::BTreeMap,
    io,
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst},
    },
    thread,
};

use crate::support::{Folder, SECRET, USER};
use files::Files;
use secret::Pair;
use wire::{Reader, Wire, text};

pub struct State {
    pub root: Folder,
    /// The name of a link and what it points to, because Windows makes links only for some users.
    pub links: Mutex<BTreeMap<String, String>>,
    /// Who the server is.
    pub key: Mutex<Arc<Pair>>,
    /// The public key that may come in, as in a file.
    pub known_key: Mutex<Option<Vec<u8>>>,
    pub logins: AtomicU32,
    /// Passwords that somebody sent, right or wrong.
    pub passwords: Mutex<Vec<String>>,
    /// Breaks the connection after so many bytes arrived or left, and forgets this.
    pub cut_after: AtomicU64,
    /// Where each piece of a file began.
    pub starts: Mutex<Vec<u64>>,
    pub is_slow: AtomicBool,
}

pub struct SshServer {
    pub port: u16,
    pub state: Arc<State>,
}

impl SshServer {
    pub fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(State {
            root: Folder::new(),
            links: Mutex::default(),
            key: Mutex::new(Arc::new(Pair::new(false))),
            known_key: Mutex::default(),
            logins: AtomicU32::new(0),
            passwords: Mutex::default(),
            cut_after: AtomicU64::new(u64::MAX),
            starts: Mutex::default(),
            is_slow: AtomicBool::new(false),
        });
        let own = state.clone();
        // It ends with the tests.
        thread::spawn(move || {
            for stream in listener.incoming() {
                let own = own.clone();
                // A client that goes away is no problem.
                thread::spawn(move || drop(talk(&own, stream.unwrap())));
            }
        });
        Self { port, state }
    }

    /// From now on another computer answers here.
    pub fn change_identity(&self) {
        *self.state.key.lock().unwrap() = Arc::new(Pair::new(false));
    }
}

fn talk(state: &State, stream: TcpStream) -> io::Result<()> {
    let key = state.key.lock().unwrap().clone();
    let mut wire = Wire::start(stream, &key)?;
    let mut files = Files::new(state);
    // What waits until the client takes more, and how much it takes.
    let (mut waiting, mut window) = (Vec::new(), 0_usize);
    let mut data = Vec::new();
    loop {
        let message = wire.read()?;
        let mut body = Reader(&message[1..]);
        match message[0] {
            // A service.
            5 => wire.write(&[&[6], &*text(body.text())].concat())?,
            50 => {
                let (user, _, way) = (body.text().to_vec(), body.text(), body.text());
                let is_in = match way {
                    b"password" => {
                        body.take(1);
                        let secret = String::from_utf8(body.text().to_vec()).unwrap();
                        state.passwords.lock().unwrap().push(secret.clone());
                        secret == SECRET
                    }
                    b"publickey" => {
                        let is_signed = body.take(1) == [1];
                        let (kind, blob) = (body.text(), body.text());
                        let is_known = state.known_key.lock().unwrap().as_deref() == Some(blob);
                        if is_known && !is_signed {
                            wire.write(&[&[60], &*text(kind), &*text(blob)].concat())?;
                            continue;
                        }
                        // Only the client is tested here, so the signature is not looked at.
                        is_known
                    }
                    _ => false,
                };
                if is_in && user == USER.as_bytes() {
                    state.logins.fetch_add(1, SeqCst);
                    wire.write(&[52])?;
                } else {
                    wire.write(&[&[51], &*text(b"password,publickey"), &[0]].concat())?;
                }
            }
            // Questions about the whole connection.
            80 => {
                body.text();
                if body.take(1) == [1] {
                    wire.write(&[82])?;
                }
            }
            90 => {
                body.text();
                let (channel, first) = (body.number(), body.number());
                window = first as usize;
                let numbers = [channel, 0, i32::MAX as u32, 32 * 1024].map(u32::to_be_bytes).concat();
                wire.write(&[&[91], &*numbers].concat())?;
            }
            93 => {
                body.number();
                window += body.number() as usize;
            }
            94 => {
                body.number();
                data.extend(body.text());
                while data.len() >= 4 {
                    let size = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
                    if data.len() < 4 + size {
                        break;
                    }
                    let message: Vec<u8> = data.drain(..4 + size).skip(4).collect();
                    let answer = files.answer(&message)?;
                    waiting.extend(text(&answer));
                }
            }
            // The client is done.
            96 | 97 => return Ok(()),
            98 => {
                body.number();
                let (what, wants_answer) = (body.text(), body.take(1) == [1]);
                let is_fine = what == b"subsystem" && body.text() == b"sftp";
                if wants_answer {
                    wire.write(&[&[if is_fine { 99 } else { 100 }], &0_u32.to_be_bytes()[..]].concat())?;
                }
            }
            _ => {}
        }
        while window > 0 && !waiting.is_empty() {
            let size = waiting.len().min(window).min(32 * 1024);
            let piece: Vec<u8> = waiting.drain(..size).collect();
            window -= size;
            wire.write(&[&[94, 0, 0, 0, 0], &*text(&piece)].concat())?;
        }
    }
}
