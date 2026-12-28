//! A folder for one test. The tests of each part of the app take this file in.

use std::{
    env,
    ffi::OsStr,
    fs,
    io::ErrorKind,
    ops::Deref,
    path::{Path, PathBuf},
    process,
    sync::Once,
    thread,
    time::{Duration, SystemTime},
};

/// All these folders are in this one.
const ALL: &str = "foldlark-tests";
/// How long an engine that is just ending may still have a file open.
const TRIES: usize = 500;
const LOOK: Duration = Duration::from_millis(10);
/// What is older belongs to a program that was ended early.
const OLD: Duration = Duration::from_secs(60 * 60);

/// It is deleted at the end of the test, also when that fails.
pub struct FreeFolder(pub PathBuf);

/// Makes a new empty folder. Windows gives process ids again, so a test program that was ended early can have left
/// a folder with the first name. Then the next free one is taken.
pub fn free_folder(name: &str) -> FreeFolder {
    static CLEANED: Once = Once::new();
    let all = env::temp_dir().join(ALL);
    fs::create_dir_all(&all).unwrap();
    // Without short names such as "ADMINI~1", as the app shows it.
    let long = fs::canonicalize(&all).unwrap();
    let all = PathBuf::from(long.to_str().unwrap().trim_start_matches(r"\\?\"));
    CLEANED.call_once(|| remove_old(&all));
    for number in 0.. {
        let folder = all.join(format!("{name}-{}-{number}", process::id()));
        match fs::create_dir(&folder) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            made => return made.map(|()| FreeFolder(folder)).unwrap(),
        }
    }
    unreachable!()
}

fn remove_old(all: &Path) {
    for folder in fs::read_dir(all).into_iter().flatten().flatten() {
        let changed = folder.metadata().and_then(|about| about.modified());
        if changed.is_ok_and(|changed| SystemTime::now().duration_since(changed).is_ok_and(|age| age > OLD)) {
            // Another test program may be deleting it as well.
            let _ = fs::remove_dir_all(folder.path());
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
