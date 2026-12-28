//! Connections that are used again, because signing in takes a second or more.

use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use backend_core::settings::Server;

use crate::{
    session::{GONE, Problem, Session, open},
    stop::Stop,
};

/// Kept for each server.
const KEPT: usize = 3;
/// After this long, the server is asked first whether it is still there.
const FRESH: Duration = Duration::from_secs(5);

struct Idle {
    server: Server,
    session: Box<dyn Session>,
    since: Instant,
}

static IDLE: Mutex<Vec<Idle>> = Mutex::new(Vec::new());

/// Runs `work` with a connection to `server`.
pub fn with<T>(
    server: &Server,
    stop: &Stop,
    work: impl FnOnce(&mut dyn Session) -> Result<T, Problem>,
) -> Result<T, Problem> {
    let mut session = take(server, stop)?;
    let result = {
        let _during = stop.during(session.aborter());
        work(&mut *session)
    };
    // After a stop or a lost connection nobody knows what the server still sends.
    if result.as_ref().err() != Some(&GONE) && !stop.is_set() && session.is_usable() {
        put_back(server, session);
    }
    if stop.is_set() { result.map_err(|_| crate::session::CANCELLED) } else { result }
}

/// Forgets the connections to `server`, such as after another password.
pub fn forget(server: &Server) {
    let old: Vec<_> = lock().extract_if(.., |idle| idle.server == *server).collect();
    // Closing may take a moment, so it happens after the lock.
    drop(old);
}

fn take(server: &Server, stop: &Stop) -> Result<Box<dyn Session>, Problem> {
    loop {
        stop.check()?;
        let found = {
            let mut idle = lock();
            idle.iter().rposition(|idle| idle.server == *server).map(|at| idle.remove(at))
        };
        let Some(mut idle) = found else { return open(server, stop) };
        let _during = stop.during(idle.session.aborter());
        if idle.since.elapsed() < FRESH || idle.session.is_alive() {
            return Ok(idle.session);
        }
    }
}

fn put_back(server: &Server, session: Box<dyn Session>) {
    let mut idle = lock();
    if idle.iter().filter(|idle| idle.server == *server).count() < KEPT {
        idle.push(Idle { server: server.clone(), session, since: Instant::now() });
    }
}

fn lock() -> MutexGuard<'static, Vec<Idle>> {
    IDLE.lock().unwrap_or_else(PoisonError::into_inner)
}
