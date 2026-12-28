//! A folder for one test. The tests of each part of the app take this file in.

use std::{
    env,
    ffi::OsStr,
    fs::{self, File},
    ops::Deref,
    path::{Path, PathBuf},
    process,
    sync::{
        LazyLock,
        atomic::{AtomicU32, Ordering},
    },
    thread,
    time::Duration,
};

/// How often a folder is tried whose files are still open.
const TRIES: usize = 500;
const LOOK: Duration = Duration::from_millis(10);

/// The folder of this program, and the file that is locked as long as it runs.
static OURS: LazyLock<(PathBuf, File)> = LazyLock::new(|| {
    let all = env::temp_dir().join("foldlark-tests");
    fs::create_dir_all(&all).unwrap();
    // Without short names such as "ADMINI~1", as the app shows it.
    let long = fs::canonicalize(&all).unwrap();
    let all = PathBuf::from(long.to_str().unwrap().trim_start_matches(r"\\?\"));
    remove_ended(&all);
    let ours = all.join(process::id().to_string());
    let lock = File::create(ours.with_extension("lock")).unwrap();
    lock.lock().unwrap();
    fs::create_dir_all(&ours).unwrap();
    (ours, lock)
});

/// It is deleted at the end of the test, also when that fails.
///
/// The app of a test may keep its database open until the program ends. Such a folder goes when the next one starts.
pub struct FreeFolder(pub PathBuf);

/// Makes a new empty folder. No other test gets the same one.
pub fn free_folder(name: &str) -> FreeFolder {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let folder = OURS.0.join(format!("{name}-{}", NEXT.fetch_add(1, Ordering::Relaxed)));
    fs::create_dir(&folder).unwrap();
    FreeFolder(folder)
}

/// Deletes what test programs left that have ended, also those that were ended by force.
fn remove_ended(all: &Path) {
    for path in fs::read_dir(all).unwrap().flatten().map(|file| file.path()) {
        let is_lock = path.extension().is_some_and(|ending| ending == "lock");
        if is_lock && File::open(&path).is_ok_and(|lock| lock.try_lock().is_ok()) {
            let folder = path.with_extension("");
            if fs::remove_dir_all(&folder).is_ok() || !folder.exists() {
                // Another program may have been faster.
                let _ = fs::remove_file(&path);
            }
        }
    }
}

impl Deref for FreeFolder {
    type Target = PathBuf;

    fn deref(&self) -> &PathBuf {
        &self.0
    }
}

impl AsRef<Path> for FreeFolder {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<OsStr> for FreeFolder {
    fn as_ref(&self) -> &OsStr {
        self.0.as_os_str()
    }
}

impl Drop for FreeFolder {
    fn drop(&mut self) {
        let is_gone = |folder: &Path| fs::remove_dir_all(folder).is_ok() || !folder.exists();
        if is_gone(&self.0) {
            return;
        }
        // The app of the test may end only after this, so the test goes on.
        let folder = self.0.clone();
        thread::spawn(move || {
            for _ in 0..TRIES {
                if is_gone(&folder) {
                    return;
                }
                thread::sleep(LOOK);
            }
        });
    }
}
