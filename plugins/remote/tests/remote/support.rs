use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU32, AtomicU64, Ordering::SeqCst},
    },
};

use backend_core::settings::{Server, ServerKind};
use backend_system::security::secrets;
use plugin_api::remote::{Answer, End, Entry, Part, Question, Step};

pub const USER: &str = "test";
pub const SECRET: &str = "s\"ecret ü";

/// A folder of its own that goes away at the end.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("foldlark-remote-{}-{}", std::process::id(), NEXT.fetch_add(1, SeqCst));
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    pub fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    pub fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).unwrap()
    }

    /// Every path below, with a slash after folders.
    pub fn all(&self) -> Vec<String> {
        fn add(top: &Path, folder: &Path, all: &mut Vec<String>) {
            for item in fs::read_dir(folder).unwrap() {
                let path = item.unwrap().path();
                let name = path.strip_prefix(top).unwrap().to_str().unwrap().replace('\\', "/");
                if path.is_dir() {
                    all.push(name + "/");
                    add(top, &path, all);
                } else {
                    all.push(name);
                }
            }
        }
        let mut all = Vec::new();
        add(&self.0, &self.0, &mut all);
        all.sort();
        all
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// An entry of this test in Windows' store of passwords. It goes away at the end.
pub struct Secret(String);

impl Secret {
    pub fn new(server: &Server, secret: &str) -> Self {
        secrets::save(&server.secret(), secret, false).unwrap();
        Self(server.secret())
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        secrets::forget(&self.0).unwrap();
    }
}

pub fn server(kind: ServerKind, port: u16) -> Server {
    Server {
        name: "Test".into(),
        kind,
        host: "127.0.0.1".into(),
        port: Some(port),
        user: USER.into(),
        is_plain: true,
        ..Server::default()
    }
}

/// Asks the library, or for SFTP the finished program.
fn answer(question: &Question, send: &dyn Fn(Part) -> bool, stopped: &dyn Fn() -> bool) -> Result<Answer, String> {
    let is_sftp = match question {
        Question::Connect(server) | Question::List { server, .. } => server.kind == ServerKind::Sftp,
        Question::Look { server, .. } | Question::Count { server, .. } => server.kind == ServerKind::Sftp,
        Question::Work { servers, .. } => servers.iter().any(|server| server.kind == ServerKind::Sftp),
    };
    if is_sftp {
        return crate::ssh::ask_program(question, send, stopped);
    }
    plugin_remote::answer(question, send, stopped).map_err(str::to_owned)
}

pub fn ask(question: &Question) -> Result<Answer, String> {
    answer(question, &|_| true, &|| false)
}

pub fn connect(server: &Server) -> Result<String, String> {
    match ask(&Question::Connect(server.clone()))? {
        Answer::Connected { folder } => Ok(folder),
        other => panic!("{other:?}"),
    }
}

pub fn list(server: &Server, folder: &str) -> Result<Vec<Entry>, String> {
    let found = Mutex::new(Vec::new());
    let question = Question::List { server: server.clone(), folder: folder.into() };
    let take = |part| {
        if let Part::Items(items) = part {
            found.lock().unwrap().extend(items);
        }
        true
    };
    answer(&question, &take, &|| false)?;
    let mut found = found.into_inner().unwrap();
    found.sort_by(|one, other| one.name.cmp(&other.name));
    Ok(found)
}

pub fn names(server: &Server, folder: &str) -> Vec<String> {
    list(server, folder).unwrap().into_iter().map(|entry| entry.name).collect()
}

pub fn look(server: &Server, path: &str) -> Option<Entry> {
    match ask(&Question::Look { server: server.clone(), path: path.into() }).unwrap() {
        Answer::Look(entry) => entry,
        other => panic!("{other:?}"),
    }
}

/// Does one step and gives its end. `stop_after` stops when so many bytes are done.
pub fn work_until(server: &Server, step: Step, stop_after: u64) -> Result<(), String> {
    let (ended, done) = (Mutex::new(None), AtomicU64::new(0));
    let take = |part| {
        match part {
            Part::Ended(0, result) => *ended.lock().unwrap() = Some(result),
            Part::Progress(progress) => {
                assert!(progress.items_done <= progress.items_total, "{progress:?}");
                assert!(progress.bytes_done <= progress.bytes_total, "{progress:?}");
                done.store(progress.bytes_done, SeqCst);
            }
            _ => {}
        }
        true
    };
    let question = Question::Work { servers: vec![server.clone()], steps: vec![step] };
    let answer = answer(&question, &take, &|| done.load(SeqCst) > stop_after);
    ended.into_inner().unwrap().unwrap_or_else(|| Err(answer.unwrap_err()))
}

pub fn work(server: &Server, step: Step) -> Result<(), String> {
    work_until(server, step, u64::MAX)
}

pub fn there(path: &str) -> End {
    End::There { server: 0, path: path.into() }
}

pub fn copy(from: End, to: End) -> Step {
    Step::Copy { from, to, replace: false, moving: false }
}

/// For each piece of a slow server.
pub fn slow_down(is_slow: bool) {
    if is_slow {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Bytes that show it when a piece is at the wrong place.
pub fn bytes(size: usize) -> Vec<u8> {
    (0..size).map(|at| (at as u32).wrapping_mul(2_654_435_761).to_le_bytes()[3]).collect()
}
