//! The user's own PowerShell scripts, as rows in the right-click menu.
//!
//! They lie in a folder of the app, and only a click starts one. Unlike add-ons they may do everything the user may,
//! because the user wrote them or put them there.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use backend_core::logs::{Job, events};
use backend_system::{operations::OperationError, shell::run_script};

use crate::{Cancel, Running, Shared, archives::Archives};

/// Long enough for real work. The menu can stop one before.
const LIMIT: Duration = Duration::from_secs(60 * 60);
/// More would not fit into a menu.
const MOST: usize = 30;

#[derive(Clone)]
pub struct Scripts {
    folder: PathBuf,
    archives: Archives,
    /// Those that run now, each as often as it was started.
    running: Arc<Mutex<Vec<(PathBuf, Cancel)>>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    /// The name of its file, without the ending.
    pub name: String,
    pub path: PathBuf,
    pub is_running: bool,
}

impl Scripts {
    pub(crate) fn new(shared: &Shared, archives: &Archives) -> Self {
        Self { folder: shared.data.join("scripts"), archives: archives.clone(), running: Arc::default() }
    }

    /// All scripts by name, sent once.
    pub fn list(&self) -> io::Result<Running<Vec<Script>>> {
        let this = self.clone();
        Running::start("scripts", move |events, _| _ = events.send(this.all()))
    }

    fn all(&self) -> Vec<Script> {
        let files = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let files = files.filter(|file| file.file_type().is_ok_and(|kind| kind.is_file()));
        let mut all: Vec<_> = files.map(|file| file.path()).filter(|path| is_script(path)).collect();
        all.sort_by_key(|path| path.as_os_str().to_ascii_lowercase());
        all.truncate(MOST);
        let running = self.running();
        let script = |path: PathBuf| Script {
            name: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            is_running: running.iter().any(|(one, _)| *one == path),
            path,
        };
        all.into_iter().map(script).collect()
    }

    /// Runs a script with the full paths of `items` as its arguments. Sends an error code when it failed.
    /// Dropping the job does not stop it, but [`Self::stop`] does.
    pub fn run(&self, script: PathBuf, items: Vec<PathBuf>) -> io::Result<Running<&'static str>> {
        let this = self.clone();
        Running::start("script", move |events, _| {
            if let Err(code) = this.run_now(&script, &items) {
                events.send(code);
            }
        })
    }

    fn run_now(&self, script: &Path, items: &[PathBuf]) -> Result<(), &'static str> {
        // Whoever asks, nothing outside of the folder starts.
        if script.parent() != Some(&self.folder) || !is_script(script) || !script.is_file() {
            return Err("not_found");
        }
        if let Some(why) = items.iter().find_map(|item| self.archives.why_closed(item)) {
            return Err(why);
        }
        let job = Job::start(events::AUTOMATION_RUN);
        let cancel = Cancel::default();
        self.running().push((script.into(), cancel.clone()));
        let result = run_script(script, items, LIMIT, &|| cancel.is_stopped());
        let mut running = self.running();
        if let Some(at) = running.iter().position(|(one, _)| one == script) {
            running.remove(at);
        }
        match result {
            Ok(()) => job.done(None),
            // The user stopped it, so there is nothing to tell. The log says so by itself.
            Err("cancelled") => return Ok(()),
            Err(code) => job.failed(code),
        }
        result
    }

    /// Ends a script, with every program it started.
    pub fn stop(&self, script: &Path) {
        self.running().iter().filter(|(one, _)| one == script).for_each(|(_, cancel)| cancel.stop());
    }

    /// The folder for scripts, made first when there is none. Sends its path or an error code.
    pub fn folder(&self) -> io::Result<Running<Result<PathBuf, &'static str>>> {
        let folder = self.folder.clone();
        Running::start("scripts folder", move |events, _| {
            let made = fs::create_dir_all(&folder).map_err(|error| OperationError::from(error).code());
            events.send(made.map(|()| folder));
        })
    }

    fn running(&self) -> MutexGuard<'_, Vec<(PathBuf, Cancel)>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn is_script(path: &Path) -> bool {
    path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("ps1"))
}

#[cfg(test)]
#[path = "../tests/unit/scripts.rs"]
mod tests;
