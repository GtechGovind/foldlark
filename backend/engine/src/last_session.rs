//! Remembers the open windows and tabs, so that the next start can bring them back.
//!
//! Before a session is brought back its file gets another name, and the next save makes a new one. When the
//! app dies in between, the next start finds only the old name. Then the session itself may be the reason, so
//! it is offered and not brought back by itself.

use std::{
    fs, io,
    path::Path,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

use backend_core::{
    logs::{Job, events},
    navigation::SavedSession,
};

use crate::{Shared, shared::replace_file};

const FILE: &str = "session.json";
/// The name of the file while its session is brought back.
const IN_USE: &str = "session.opening";
/// Much larger than anything we write.
const MOST_BYTES: u64 = 16 * 1024 * 1024;
/// The small file is in the own folder of the app and is asked for before the window, so this is only for a disk
/// that hangs. A shorter wait would lose the tabs whenever the PC is busy.
const PATIENCE: Duration = Duration::from_secs(5);

/// The session of the last time. Cheap to clone.
#[derive(Clone)]
pub struct LastSession {
    folder: Arc<Path>,
    memory: Arc<(Mutex<Memory>, Condvar)>,
    /// Held while the file is written, so that an older session never comes last.
    writing: Arc<Mutex<()>>,
    /// Off in a private copy, which leaves nothing behind.
    is_kept: bool,
}

#[derive(Default)]
struct Memory {
    reading: Reading,
    /// What is still to be written.
    waiting: Option<SavedSession>,
    /// As the file has it.
    written: Option<SavedSession>,
}

#[derive(Default)]
enum Reading {
    #[default]
    NotBegun,
    Begun,
    Ready(LastTime),
}

/// How the app ended the last time.
#[derive(Clone, Debug, PartialEq)]
pub enum LastTime {
    /// There was none, or the disk hangs.
    Nothing,
    Session(SavedSession),
    /// The app ended while it was bringing this back.
    Crashed(SavedSession),
    /// The file cannot be read, with a short reason.
    Broken(&'static str),
}

impl LastSession {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self { folder: shared.data.clone(), memory: Arc::default(), writing: Arc::default(), is_kept: true }
    }

    /// Neither reads nor writes anything.
    pub(crate) fn none(shared: &Shared) -> Self {
        Self { is_kept: false, ..Self::new(shared) }
    }

    /// Begins to read the file, away from the window. Call it as early as possible.
    pub fn prepare(&self) {
        if !self.is_kept {
            return;
        }
        let mut memory = self.memory();
        if matches!(memory.reading, Reading::NotBegun) {
            memory.reading = Reading::Begun;
            let session = self.clone();
            // Without a thread the app starts without its last tabs.
            let _ = thread::Builder::new().name("last session".into()).spawn(move || {
                let last = read(&session.folder);
                session.memory().reading = Reading::Ready(last);
                session.memory.1.notify_all();
            });
        }
    }

    /// What was open the last time, once. Waits for the file, but not for a disk that hangs.
    pub fn take(&self) -> LastTime {
        self.prepare();
        let is_reading = |memory: &mut Memory| matches!(memory.reading, Reading::Begun);
        let waited = self.memory.1.wait_timeout_while(self.memory(), PATIENCE, is_reading);
        let (mut memory, _) = waited.unwrap_or_else(PoisonError::into_inner);
        match &mut memory.reading {
            Reading::Ready(last) => std::mem::replace(last, LastTime::Nothing),
            // An answer that still comes stays there for somebody who asks for it.
            _ => LastTime::Nothing,
        }
    }

    /// Saves this session on another thread, unless it is the one that was saved last.
    pub fn save(&self, session: SavedSession) {
        if !self.is_kept {
            return;
        }
        let mut memory = self.memory();
        if memory.waiting.as_ref().or(memory.written.as_ref()) == Some(&session) {
            return;
        }
        memory.waiting = Some(session);
        drop(memory);
        let session = self.clone();
        // Without a thread it is saved with the next change, or at the end.
        let _ = thread::Builder::new().name("save session".into()).spawn(move || session.finish());
    }

    /// Writes what is not written yet. Waits for the disk, so only for the end of the app.
    pub fn finish(&self) {
        let _one = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(session) = self.memory().waiting.take() else { return };
        let job = Job::start(events::SESSION_SAVE);
        match write(&self.folder, &session) {
            Ok(()) => {
                job.done(Some(session.windows.len() as u64));
                self.memory().written = Some(session);
            }
            // The next change tries again. Until then the older session stays on the disk.
            Err(error) => job.failed(code(&error)),
        }
    }

    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.memory.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn read(folder: &Path) -> LastTime {
    let (file, in_use) = (folder.join(FILE), folder.join(IN_USE));
    // A session that was saved after the crash is newer than the one that crashed.
    let crashed = match fs::rename(&file, &in_use) {
        Ok(()) => false,
        Err(error) if error.kind() == io::ErrorKind::NotFound => true,
        // Such as a folder that is read-only. Nothing is marked then, but the tabs come back.
        Err(_) => return read_file(&file).unwrap_or_else(|error| LastTime::Broken(code(&error))),
    };
    match read_file(&in_use) {
        Ok(LastTime::Session(session)) if crashed => LastTime::Crashed(session),
        Ok(last) => last,
        Err(error) if error.kind() == io::ErrorKind::NotFound => LastTime::Nothing,
        Err(error) => LastTime::Broken(code(&error)),
    }
}

fn read_file(file: &Path) -> io::Result<LastTime> {
    if fs::metadata(file)?.len() > MOST_BYTES {
        return Ok(LastTime::Broken("too_large"));
    }
    Ok(SavedSession::read(&fs::read(file)?).map_or(LastTime::Broken("broken"), LastTime::Session))
}

fn write(folder: &Path, session: &SavedSession) -> io::Result<()> {
    let text = session.write().ok_or(io::ErrorKind::InvalidData)?;
    replace_file(folder, FILE, &text)?;
    // It came back well. When this fails, the newer file is read first anyway.
    let _ = fs::remove_file(folder.join(IN_USE));
    Ok(())
}

/// A short fixed reason, for the log.
fn code(error: &io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::PermissionDenied => "access_denied",
        io::ErrorKind::StorageFull => "disk_full",
        _ => "failed",
    }
}

#[cfg(test)]
#[path = "../tests/unit/last_session.rs"]
mod tests;
