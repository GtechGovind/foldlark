//! A folder for one test. The unit tests of each part of the app take this file in.

use std::{env, fs, io::ErrorKind, path::PathBuf, process};

/// Makes a new empty folder. Windows gives process ids again, so a test program that was ended early can have left
/// a folder with the first name. Then the next free one is taken.
pub fn free_folder(name: &str) -> PathBuf {
    for number in 0.. {
        let folder = env::temp_dir().join(format!("foldlark-{name}-{}-{number}", process::id()));
        match fs::create_dir(&folder) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            made => return made.map(|()| folder).unwrap(),
        }
    }
    unreachable!()
}
