//! SFTP through Windows' own `ssh.exe`, which does everything secret.

pub mod askpass;
mod sftp;
mod talk;

use std::{
    io::{self, Read, Write},
    process::{Child, ChildStdin, ChildStdout},
    sync::{Arc, Mutex, PoisonError},
};

use backend_core::{items::ItemKind, logs::ledger::Connection, settings::Server};
use backend_system::security::secrets;
use plugin_api::remote::{
    Entry,
    codes::{NEEDS_PASSWORD, WRONG_PASSWORD},
};

use crate::{
    session::{GONE, Problem, Sending, Session},
    stop::Stop,
};
pub use sftp::{Sftp, read_full};
use talk::{Check, Told, start};

pub const IDENTITY_CHANGED: Problem = "identity_changed";

pub struct Ssh {
    sftp: Sftp<Counted<ChildStdout>, Counted<ChildStdin>>,
    program: Arc<Program>,
}

/// Counts for the list of connections what goes through it. SSH itself adds a little to that.
struct Counted<T>(T, Arc<Connection>);

impl<T: Read> Read for Counted<T> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let size = self.0.read(buffer)?;
        self.1.received(size as u64);
        Ok(size)
    }
}

impl<T: Write> Write for Counted<T> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let size = self.0.write(bytes)?;
        self.1.sent(size as u64);
        Ok(size)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// The running `ssh.exe`. It ends with the session.
struct Program(Mutex<Child>);

impl Program {
    fn end(&self) {
        let mut child = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // An error means that it has ended by itself.
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        self.end();
    }
}

/// How the server proves who it is now, such as "ssh-ed25519 SHA256:...". Nothing is sent to it but the greeting.
pub fn identity(server: &Server, stop: &Stop) -> Result<String, Problem> {
    let (program, told, _line) = run(server, Check::Unknown)?;
    let _during = stop.during(aborter(&program));
    // Without a known server it ends by itself.
    let told = told.wait();
    stop.check()?;
    told.identity.clone().ok_or_else(|| told.problem())
}

pub fn open(server: &Server, stop: &Stop) -> Result<Ssh, Problem> {
    let identity = server.identity.as_deref().ok_or("unknown_identity")?;
    let has_secret = secrets::read(&server.secret()).map_err(|_| NEEDS_PASSWORD)?.is_some();
    if server.key.is_none() && !has_secret {
        return Err(NEEDS_PASSWORD);
    }
    if server.key.as_ref().is_some_and(|key| !key.is_file()) {
        return Err("no_key_file");
    }
    let (program, told, line) = run(server, Check::Is(identity))?;
    let line = Arc::new(line);
    let _during = stop.during(aborter(&program));
    let (input, output) = {
        let mut child = program.0.lock().unwrap_or_else(PoisonError::into_inner);
        (Counted(child.stdout.take().ok_or(GONE)?, line.clone()), Counted(child.stdin.take().ok_or(GONE)?, line))
    };
    match Sftp::start(input, output) {
        Ok(sftp) => Ok(Ssh { sftp, program }),
        Err(_) => {
            stop.check()?;
            let told = told.wait();
            Err(match told.problem() {
                // The key is locked, and nobody said with what.
                WRONG_PASSWORD if !has_secret && told.wanted_secret => NEEDS_PASSWORD,
                WRONG_PASSWORD if server.key.is_some() && !told.wanted_secret => "key_refused",
                problem => problem,
            })
        }
    }
}

fn run(server: &Server, check: Check) -> Result<(Arc<Program>, Told, Connection), Problem> {
    let (child, told, line) = start(server, check)?;
    Ok((Arc::new(Program(Mutex::new(child))), told, line))
}

fn aborter(program: &Arc<Program>) -> Box<dyn Fn() + Send> {
    let program = program.clone();
    Box::new(move || program.end())
}

impl Session for Ssh {
    fn start(&mut self) -> Result<String, Problem> {
        self.sftp.real("")
    }

    fn is_alive(&mut self) -> bool {
        self.sftp.real("").is_ok()
    }

    fn list(&mut self, folder: &str, found: &mut dyn FnMut(Vec<Entry>)) -> Result<(), Problem> {
        self.sftp.list(folder, found)
    }

    fn look(&mut self, path: &str) -> Result<Option<Entry>, Problem> {
        self.sftp.look(path)
    }

    fn new_folder(&mut self, path: &str) -> Result<(), Problem> {
        self.sftp.new_folder(path)
    }

    fn remove(&mut self, path: &str, kind: ItemKind) -> Result<(), Problem> {
        self.sftp.remove(path, kind)
    }

    fn rename(&mut self, from: &str, to: &str, _: ItemKind, replace: bool) -> Result<(), Problem> {
        self.sftp.rename(from, to, replace)
    }

    fn sending(&self) -> Sending {
        Sending::GoesOn { unsure: sftp::UNSURE }
    }

    fn read(
        &mut self,
        path: &str,
        from: u64,
        take: &mut dyn FnMut(&[u8]) -> Result<(), Problem>,
    ) -> Result<(), Problem> {
        self.sftp.read(path, from, take)
    }

    fn write(&mut self, path: &str, from: u64, _: u64, input: &mut dyn Read) -> Result<(), Problem> {
        self.sftp.write(path, from, input)
    }

    fn set_modified(&mut self, path: &str, seconds: u64) {
        let _ = self.sftp.set_modified(path, u32::try_from(seconds).unwrap_or(u32::MAX));
    }

    fn aborter(&self) -> Box<dyn Fn() + Send> {
        aborter(&self.program)
    }
}
