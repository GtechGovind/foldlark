//! What the rights were before somebody took ownership. Only administrators can change these files, and only they
//! and the user who took ownership can read them.

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use backend_core::operations::admin::RightsNote;
use backend_system::{
    folders::{For, Held},
    security::{rights, set_rights},
};

/// Larger than any note we write.
const LARGEST: u64 = 64 * 1024 * 1024;
/// More notes than anybody needs.
const MOST: u64 = 10_000;

/// Writes a new note to the disk and gives its number.
pub fn write(folder: &Path, note: &RightsNote) -> io::Result<u64> {
    let text = serde_json::to_vec(note)?;
    fs::create_dir_all(folder)?;
    for number in 1..MOST {
        let path = path(folder, number);
        let mut file = match File::create_new(&path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            file => file?,
        };
        let written = protect(&path, &note.user).and_then(|()| file.write_all(&text)).and_then(|()| file.sync_all());
        if let Err(error) = written {
            drop(file);
            let _ = fs::remove_file(path);
            return Err(error);
        }
        return Ok(number);
    }
    Err(io::ErrorKind::QuotaExceeded.into())
}

pub fn read(folder: &Path, number: u64) -> io::Result<RightsNote> {
    let mut text = Vec::new();
    File::open(path(folder, number))?.take(LARGEST).read_to_end(&mut text)?;
    Ok(serde_json::from_slice(&text)?)
}

pub fn remove(folder: &Path, number: u64) -> io::Result<()> {
    fs::remove_file(path(folder, number))
}

/// Before anything is in the file. The names in it are nobody else's business.
fn protect(path: &Path, user: &str) -> io::Result<()> {
    let file = Held::open(path, For::Rights)?;
    let now = rights(&file)?;
    let owner = now.split_once("D:").map_or("", |(owner, _)| owner);
    // Windows itself, administrators, and the user, who may only read.
    set_rights(&file, &format!("{owner}D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FR;;;{user})"))
}

fn path(folder: &Path, number: u64) -> PathBuf {
    folder.join(format!("{number}.json"))
}
