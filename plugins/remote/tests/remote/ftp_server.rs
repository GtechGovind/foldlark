//! A small FTP server for one folder.

use std::{
    fs::{self, OpenOptions},
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst},
    },
    thread,
};

use crate::support::{Folder, SECRET, USER, slow_down};

pub struct FtpServer {
    pub port: u16,
    pub state: Arc<State>,
}

pub struct State {
    pub root: Folder,
    /// Knows only what servers knew in 1985.
    pub is_old: bool,
    /// Breaks every connection after so many bytes of contents, and forgets this.
    pub cut_after: AtomicU64,
    /// Where contents began, for each file.
    pub starts: Mutex<Vec<u64>>,
    pub logins: AtomicU32,
    pub is_slow: AtomicBool,
}

impl FtpServer {
    pub fn new(is_old: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(State {
            root: Folder::new(),
            is_old,
            cut_after: AtomicU64::new(u64::MAX),
            starts: Mutex::default(),
            logins: AtomicU32::new(0),
            is_slow: AtomicBool::new(false),
        });
        let own = state.clone();
        // It ends with the tests.
        thread::spawn(move || {
            for stream in listener.incoming() {
                let own = own.clone();
                // A client that goes away is no problem.
                thread::spawn(move || drop(Talk::new(own, stream.unwrap()).run()));
            }
        });
        Self { port, state }
    }
}

struct Talk {
    state: Arc<State>,
    input: BufReader<TcpStream>,
    output: TcpStream,
    listener: Option<TcpListener>,
    start: u64,
    from: PathBuf,
    folder: String,
}

impl Talk {
    fn new(state: Arc<State>, stream: TcpStream) -> Self {
        let output = stream.try_clone().unwrap();
        let folder = "/".to_owned();
        Self { state, input: BufReader::new(stream), output, listener: None, start: 0, from: PathBuf::new(), folder }
    }

    fn say(&mut self, words: &str) -> std::io::Result<()> {
        self.output.write_all(format!("{words}\r\n").as_bytes())
    }

    fn path(&self, name: &str) -> PathBuf {
        let name = if name.is_empty() { &*self.folder } else { name };
        assert!(name.starts_with('/') && !name.split('/').any(|part| part == ".."), "{name}");
        self.state.root.0.join(name.trim_start_matches('/'))
    }

    fn run(mut self) -> std::io::Result<()> {
        self.say("220-Hello\r\n220 there")?;
        let mut user = String::new();
        loop {
            let mut line = String::new();
            if self.input.read_line(&mut line)? == 0 {
                return Ok(());
            }
            let line = line.trim_end_matches(['\r', '\n']);
            let (command, rest) = line.split_once(' ').unwrap_or((line, ""));
            let path = if rest.starts_with('/') || rest.is_empty() { self.path(rest) } else { PathBuf::new() };
            let done = |result: std::io::Result<()>| match result {
                Ok(()) => "250 Done",
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => "550 No such file",
                Err(_) => "550 Something else",
            };
            match command {
                "USER" => {
                    user = rest.into();
                    self.say("331 Password?")?;
                }
                "PASS" if (&*user, rest) == (USER, SECRET) => {
                    self.state.logins.fetch_add(1, SeqCst);
                    self.say("230 In")?;
                }
                "PASS" => self.say("530 Login incorrect")?,
                "FEAT" if !self.state.is_old => self.say("211-Features\r\n MLST type*;size*;\r\n MFMT\r\n211 End")?,
                "MFMT" if !self.state.is_old => self.say("213 Fine")?,
                "TYPE" | "NOOP" => self.say("200 Fine")?,
                "PWD" => self.say("257 \"/\" is here")?,
                "CWD" if path.is_dir() => {
                    self.folder = rest.into();
                    self.say("250 There")?;
                }
                "CWD" => self.say("550 No such folder")?,
                "EPSV" | "PASV" if command == "PASV" || !self.state.is_old => {
                    let listener = TcpListener::bind("127.0.0.1:0")?;
                    let port = listener.local_addr()?.port();
                    self.listener = Some(listener);
                    // Another address, which nobody may follow.
                    let old = format!("227 Entering Passive Mode (10,1,2,3,{},{})", port >> 8, port & 255);
                    self.say(&if command == "PASV" { old } else { format!("229 Extended (|||{port}|)") })?;
                }
                "REST" => {
                    self.start = rest.parse().unwrap();
                    self.say("350 From there")?;
                }
                "MLSD" | "LIST" if path.is_dir() && (command == "LIST" || !self.state.is_old) => {
                    self.say("150 Here it comes")?;
                    let mut data = self.listener.take().unwrap().accept()?.0;
                    for item in fs::read_dir(path)? {
                        let item = item?;
                        let (look, name) = (item.metadata()?, item.file_name().into_string().unwrap());
                        let line = if command == "LIST" {
                            let kind = if look.is_dir() { 'd' } else { '-' };
                            format!("{kind}rw-r--r-- 1 o g {} Jan  2 2024 {name}\r\n", look.len())
                        } else {
                            let kind = if look.is_dir() { "dir" } else { "file" };
                            format!("type={kind};size={};modify=20240102030405; {name}\r\n", look.len())
                        };
                        data.write_all(line.as_bytes())?;
                    }
                    drop(data);
                    self.say("226 Done")?;
                }
                "RETR" if path.is_file() => self.contents(path, false)?,
                "STOR" | "APPE" => self.contents(path, true)?,
                "MLSD" | "RETR" => self.say("550 No such file")?,
                "MKD" => self.say(if fs::create_dir(path).is_ok() { "257 Made" } else { "550 Failed" })?,
                "RMD" => self.say(done(fs::remove_dir(path)))?,
                "DELE" => self.say(done(fs::remove_file(path)))?,
                "RNFR" => {
                    let is_there = path.exists();
                    self.from = path;
                    self.say(if is_there { "350 And to?" } else { "550 No such file" })?;
                }
                "RNTO" => self.say(done(fs::rename(&self.from, path)))?,
                _ => self.say("502 What?")?,
            }
            if command == "STOR" {
                self.start = 0;
            }
        }
    }

    fn contents(&mut self, path: PathBuf, is_upload: bool) -> std::io::Result<()> {
        self.say("150 Here it comes")?;
        let mut data = self.listener.take().unwrap().accept()?.0;
        let mut file = OpenOptions::new().read(true).write(is_upload).create(is_upload).truncate(false).open(path)?;
        let mut start = std::mem::take(&mut self.start);
        if is_upload {
            // "APPE" goes on at the end, and we never send "STOR" for a file that is there already.
            start = file.metadata()?.len();
        }
        file.seek(SeekFrom::Start(start))?;
        self.state.starts.lock().unwrap().push(start);
        let (mut done, mut piece) = (0, vec![0; 64 * 1024]);
        loop {
            slow_down(self.state.is_slow.load(SeqCst));
            let size = if is_upload { data.read(&mut piece)? } else { file.read(&mut piece)? };
            if size == 0 {
                drop(data);
                return self.say("226 Done");
            }
            if is_upload {
                file.write_all(&piece[..size])?
            } else {
                data.write_all(&piece[..size])?
            }
            done += size as u64;
            if done > self.state.cut_after.load(SeqCst) {
                self.state.cut_after.store(u64::MAX, SeqCst);
                return Err(std::io::ErrorKind::ConnectionReset.into());
            }
        }
    }
}
