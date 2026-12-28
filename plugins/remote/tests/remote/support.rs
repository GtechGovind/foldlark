use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering::SeqCst},
    },
};

use backend_core::settings::{Server, ServerKind};
use plugin_api::{
    Wish,
    remote::{Answer, End, Entry, Part, Question, Step},
};

pub use crate::shared::*;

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
    let wish = || Wish::stop_if(stopped());
    plugin_remote::answer(question, send, &wish).map_err(str::to_owned)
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

/// Bytes that show it when a piece is at the wrong place.
pub fn bytes(size: usize) -> Vec<u8> {
    (0..size).map(|at| (at as u32).wrapping_mul(2_654_435_761).to_le_bytes()[3]).collect()
}

/// A folder called `name` in `folder` that leads to `target` beside it. Only the junction goes away at the end.
pub struct Junction(PathBuf);

impl Junction {
    pub fn new(folder: &Path, name: &str, target: &str) -> Self {
        let link = folder.join(name);
        let made = Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(folder.join(target)).output();
        assert!(made.unwrap().status.success());
        Self(link)
    }
}

impl Drop for Junction {
    fn drop(&mut self) {
        // The test may have removed it.
        let _ = std::fs::remove_dir(&self.0);
    }
}
