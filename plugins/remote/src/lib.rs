//! Folders on other computers: SFTP, FTP, WebDAV and S3.
//!
//! Only the servers that the user added are ever contacted. Passwords are read from Windows' own store and are in no
//! message, log or command line.

mod ftp;
mod here;
mod net;
mod pool;
mod session;
mod ssh;
mod stop;
mod time;
mod web;
mod work;

use std::{
    sync::mpsc::{RecvTimeoutError, channel},
    thread,
    time::{Duration, Instant},
};

use backend_core::{
    navigation::to_name,
    settings::{Server, ServerKind},
};
use plugin_api::{
    Wish,
    remote::{Answer, Part, Question},
};

pub use ssh::askpass;

use session::{FAILED, Problem};
use stop::Stop;

/// Without news, the app hears at least this often that we are at work.
const BEAT: Duration = Duration::from_secs(1);

/// Answers one question of the app. `send` gives false when nobody wants the rest.
pub fn answer(question: &Question, send: &dyn Fn(Part) -> bool, wish: &dyn Fn() -> Wish) -> Result<Answer, Problem> {
    let stop = Stop::default();
    let (parts, news) = channel();
    thread::scope(|scope| {
        let work = || {
            // The other end is there until this thread has ended.
            let result = answer_now(question, &stop, &|part| _ = parts.send(part));
            drop(parts);
            result
        };
        let work = thread::Builder::new().name("remote".into()).spawn_scoped(scope, work).map_err(|_| FAILED)?;
        let mut told = Instant::now();
        loop {
            match wish() {
                Wish::Stop => stop.set(),
                now => stop.rest(now == Wish::Rest),
            }
            let part = match news.recv_timeout(Duration::from_millis(50)) {
                Ok(part) => part,
                Err(RecvTimeoutError::Timeout) if told.elapsed() >= BEAT => Part::Busy,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            // How each step ended is told even after a stop.
            if !stop.is_set() || matches!(part, Part::Ended(..)) {
                told = Instant::now();
                if !send(part) {
                    stop.set();
                }
            }
        }
        work.join().unwrap_or(Err(FAILED))
    })
}

fn answer_now(question: &Question, stop: &Stop, send: &(dyn Fn(Part) + Sync)) -> Result<Answer, Problem> {
    match question {
        Question::Connect(server) => connect(server, stop),
        Question::List { server, folder } => {
            pool::with(server, stop, |session| session.list(folder, &mut |items| send(Part::Items(items))))?;
            Ok(Answer::Done)
        }
        Question::Look { server, path } => Ok(Answer::Look(pool::with(server, stop, |session| session.look(path))?)),
        Question::Count { server, paths } => work::count(server, paths, stop),
        Question::Work { servers, steps } => work::run(servers, steps, stop, send),
    }
}

fn connect(server: &Server, stop: &Stop) -> Result<Answer, Problem> {
    if server.kind == ServerKind::Sftp && server.is_usable() && server.identity.is_none() {
        return Ok(Answer::Identity { shown: ssh::identity(server, stop)? });
    }
    // With what the user may just have changed, such as the password.
    pool::forget(server);
    let folder = pool::with(server, stop, |session| {
        if server.folder.trim_matches(['/', ' ']).is_empty() { session.start() } else { Ok(folder_of(server)) }
    });
    match folder {
        // Another computer answers, or somebody is in between. The app shows both.
        Err(ssh::IDENTITY_CHANGED) => Ok(Answer::Identity { shown: ssh::identity(server, stop)? }),
        folder => Ok(Answer::Connected { folder: folder? }),
    }
}

/// The folder that the user named, as paths are.
fn folder_of(server: &Server) -> String {
    let names = server.folder.trim().split('/').filter(|name| !matches!(*name, "" | "." | ".."));
    names.map(|name| to_name(name.as_bytes())).collect::<Vec<_>>().join("/")
}
