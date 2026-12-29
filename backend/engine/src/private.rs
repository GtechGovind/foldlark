//! A copy of the app that remembers nothing after it ends.
//!
//! It runs in its own process, next to the usual one. The database is only in memory, and all files are in a
//! folder of their own that is deleted at the end. From the user's data it only reads the settings.

use std::{
    env,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{self, Command},
    time::{SystemTime, UNIX_EPOCH},
};

use backend_system::security::secrets;

use crate::{Engine, Running, Shared, last_session::LastSession};

/// The argument that starts such a copy.
pub const ARGUMENT: &str = "--private";
/// Our folders have names that start with this.
const START: &str = "undofold-private-";

/// `FILE_FLAG_DELETE_ON_CLOSE`: Windows deletes the file with the process, also after a crash.
const DELETE_ON_CLOSE: u32 = 0x0400_0000;

/// Where a private copy keeps its files. Deletes them when dropped.
pub struct PrivateFolder {
    pub path: PathBuf,
    /// While this is there, no other copy deletes the folder.
    _lock: File,
}

impl PrivateFolder {
    /// Makes an empty one inside `inside`, which is the user's temporary folder.
    pub fn new(inside: &Path) -> io::Result<Self> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let path = inside.join(format!("{START}{}-{now:x}", process::id()));
        // First the lock, so that the folder is never without one.
        let lock =
            OpenOptions::new().write(true).create_new(true).custom_flags(DELETE_ON_CLOSE).open(lock_of(&path))?;
        fs::create_dir(&path)?;
        Ok(Self { path, _lock: lock })
    }
}

impl Drop for PrivateFolder {
    fn drop(&mut self) {
        remove(&self.path);
    }
}

/// Deletes the folder and the passwords of its window. What is still in use goes at the next start of the app.
fn remove(folder: &Path) {
    if let Some(name) = folder.file_name() {
        let _ = secrets::forget_all(&format!("{}:", name.to_string_lossy()));
    }
    let _ = fs::remove_dir_all(folder);
}

fn lock_of(folder: &Path) -> PathBuf {
    let mut name = OsString::from(folder);
    name.push(".lock");
    name.into()
}

impl Engine {
    /// The engine of a private copy. `data` is the folder of the usual one, and nothing in it changes.
    pub fn private(data: &Path, folder: &PrivateFolder) -> io::Result<Self> {
        match fs::copy(data.join("settings.json"), folder.path.join("settings.json")) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        // Copies, so that the look is the same and a change to one stays here.
        copy_files(&data.join("themes"), &folder.path.join("themes"))?;
        let shared = Shared::in_memory(&folder.path, data).map_err(|error| io::Error::other(error.code()))?;
        let engine = Self::with(&shared);
        let sharing = engine.sharing.clone().forgetful();
        let engine = Self { is_private: true, last_session: LastSession::none(&shared), sharing, ..engine };
        // Its own lists of files and their text would take long to make. Searching reads the folders instead.
        // And other devices see only the usual copy.
        engine.settings.try_out(|settings| {
            (settings.index, settings.text_index, settings.keep_running) = (false, false, false);
            settings.receive_nearby = false;
            settings.known_devices.clear();
            // What is changed here must not reach the user's other PCs.
            settings.shared_folder.clear();
            // They are in the folder of the usual copy, and could keep something about what is opened here.
            settings.extensions.clear();
        });
        Ok(engine)
    }

    /// Starts a private copy of this program. Sends whether that worked.
    pub fn open_private(&self) -> io::Result<Running<bool>> {
        Running::start("open private", |events, _| {
            let started = env::current_exe().and_then(|program| Command::new(program).arg(ARGUMENT).spawn());
            events.send(started.is_ok());
        })
    }
}

/// Copies the files right inside `from`. A folder that is not there has none.
fn copy_files(from: &Path, to: &Path) -> io::Result<()> {
    let Ok(entries) = fs::read_dir(from) else { return Ok(()) };
    fs::create_dir_all(to)?;
    for entry in entries.flatten().filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file())) {
        fs::copy(entry.path(), to.join(entry.file_name()))?;
    }
    Ok(())
}

/// Deletes what private copies left behind when the PC or they themselves ended suddenly.
pub fn clean_up(inside: &Path) {
    for entry in fs::read_dir(inside).into_iter().flatten().flatten() {
        let is_ours = entry.file_name().to_string_lossy().starts_with(START);
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        // The lock goes away with its process.
        if is_ours && is_folder && matches!(lock_of(&entry.path()).try_exists(), Ok(false)) {
            remove(&entry.path());
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/private.rs"]
mod tests;
