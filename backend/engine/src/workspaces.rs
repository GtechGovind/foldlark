//! Named sets of tabs and panes. They have a file of their own, `workspaces.json`.
//!
//! The file is read again for each piece of work. It is small, and so an edit from outside is never lost.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use backend_core::{
    logs::{Job, events},
    navigation::SavedWindow,
    organise::{self, WorkspaceError},
};

use crate::{Running, Shared, shared::replace_file};

const FILE: &str = "workspaces.json";

/// `Err` is a short fixed reason.
type Done<T = ()> = Result<T, &'static str>;

/// Cheap to clone.
#[derive(Clone)]
pub struct Workspaces {
    folder: Arc<Path>,
    /// How the open windows look, and is not yet written.
    waiting: Arc<Mutex<Vec<SavedWindow>>>,
    /// Held while the file is read and written, so that no change is lost.
    file: Arc<Mutex<()>>,
}

impl Workspaces {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self { folder: shared.data.clone(), waiting: Arc::default(), file: Arc::default() }
    }

    /// All names, in the order in which they were made.
    pub fn names(&self) -> io::Result<Running<Done<Vec<String>>>> {
        self.work(|all| Ok(all.names().map(str::to_owned).collect()))
    }

    /// The tabs of a workspace, as its window left them.
    pub fn open(&self, name: &str) -> io::Result<Running<Done<SavedWindow>>> {
        let name = name.to_owned();
        self.work(move |all| all.get(&name).ok_or(WorkspaceError::NotThere))
    }

    /// Makes a new workspace with the name that `window` gives.
    pub fn add(&self, window: SavedWindow) -> io::Result<Running<Done>> {
        self.work(move |all| all.add(window))
    }

    pub fn rename(&self, old: &str, new: &str) -> io::Result<Running<Done>> {
        let (old, new) = (old.to_owned(), new.to_owned());
        self.work(move |all| all.rename(&old, &new))
    }

    /// Forgets the name and its tabs. Files and folders are not touched.
    pub fn remove(&self, name: &str) -> io::Result<Running<Done>> {
        let name = name.to_owned();
        self.work(move |all| all.remove(&name))
    }

    /// Writes how the windows look into their workspaces, on another thread.
    pub fn keep(&self, windows: &[SavedWindow]) {
        let mut waiting = lock(&self.waiting);
        for window in windows.iter().filter(|window| window.workspace.is_some()) {
            waiting.retain(|other| other.workspace != window.workspace);
            waiting.push(window.clone());
        }
        if !waiting.is_empty() {
            let all = self.clone();
            // Without a thread it is written with the next change, or at the end.
            let _ = std::thread::Builder::new().name("save workspaces".into()).spawn(move || all.finish());
        }
    }

    /// Writes what is not written yet. Waits for the disk, so only for the end of the app.
    pub fn finish(&self) {
        if !lock(&self.waiting).is_empty() {
            // The failure is in the log, and the tabs are also in the session.
            let _ = self.change(|_| Ok(()));
        }
    }

    fn work<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut organise::Workspaces) -> Result<T, WorkspaceError> + Send + 'static,
    ) -> io::Result<Running<Done<T>>> {
        let all = self.clone();
        Running::start("workspaces", move |events, _| _ = events.send(all.change(work)))
    }

    /// Reads the file, takes in what waits, and writes it when something is new.
    fn change<T>(&self, work: impl FnOnce(&mut organise::Workspaces) -> Result<T, WorkspaceError>) -> Done<T> {
        let _one = lock(&self.file);
        let before = self.read()?;
        let mut all = before.clone();
        let waiting = std::mem::take(&mut *lock(&self.waiting));
        waiting.iter().cloned().for_each(|window| all.keep(window));
        let result = work(&mut all).map_err(WorkspaceError::code);
        if all != before {
            let job = Job::start(events::WORKSPACE_SAVE);
            let text = all.write().ok_or("failed")?;
            if let Err(error) = replace_file(&self.folder, FILE, &text) {
                let code = code(&error);
                job.failed(code);
                // The next change tries again, unless a newer look of the window came in between.
                let mut newer = lock(&self.waiting);
                for window in waiting {
                    if newer.iter().all(|other| other.workspace != window.workspace) {
                        newer.push(window);
                    }
                }
                return Err(code);
            }
            job.done(Some(all.names().count() as u64));
        }
        result
    }

    fn read(&self) -> Done<organise::Workspaces> {
        let file = self.folder.join(FILE);
        match fs::read(&file) {
            Ok(text) => organise::Workspaces::read(&text).ok_or_else(|| {
                // Said once. After that a new file is made, and the old one is still there.
                match fs::rename(&file, self.free_place()) {
                    Ok(()) => "damaged",
                    Err(error) => code(&error),
                }
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(organise::Workspaces::default()),
            Err(error) => Err(code(&error)),
        }
    }

    /// For a file that cannot be read, so that nothing is lost.
    fn free_place(&self) -> PathBuf {
        let mut places = (1..).map(|number| self.folder.join(format!("{FILE}.damaged-{number}")));
        places.find(|place| !place.exists()).unwrap_or_default()
    }
}

/// A panic in another worker does not make the list itself wrong, so carry on.
fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A short fixed reason, for the log and the message.
fn code(error: &io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => "access_denied",
        io::ErrorKind::StorageFull => "disk_full",
        _ => "failed",
    }
}

#[cfg(test)]
#[path = "../tests/unit/workspaces.rs"]
mod tests;
