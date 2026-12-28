//! A closer look at any file or folder: its bytes, its details, the text in a picture, and what a folder holds.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use backend_system::{
    folders::{Found, sum_up_and_see},
    media::{MediaError, PreviewFile, picture_text, read_details},
};

pub use backend_system::media::PictureText;

use super::Media;
use crate::{Running, sums::Sum};

/// Numbers that change faster cannot be read.
const SHOW_EVERY: Duration = Duration::from_millis(200);
/// How many of the newest files a folder shows.
const NEWEST: usize = 8;

/// A part of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bytes {
    pub at: u64,
    pub bytes: Vec<u8>,
    /// Of the whole file, now.
    pub size: u64,
}

/// What is known about a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    pub size: u64,
    pub created: Option<SystemTime>,
    pub modified: Option<SystemTime>,
    /// In the order of the names that were asked for. Empty for what the file does not say.
    pub details: Vec<String>,
}

/// What is known so far about a folder with everything inside.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inside {
    pub sum: Sum,
    /// The newest first. Hidden files are left out.
    pub newest: Vec<NewFile>,
    pub is_done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewFile {
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
}

impl Media {
    /// Up to `count` bytes from `at`. An error is a short fixed reason.
    pub fn bytes(&self, path: PathBuf, at: u64, count: usize) -> io::Result<Running<Result<Bytes, &'static str>>> {
        let parts = self.0.clone();
        Running::start("preview bytes", move |events, cancel| {
            let file = parts.on_disk(path, &|| cancel.is_stopped());
            events.send(file.and_then(|file| bytes(&file, at, count).map_err(|error| error.code())));
        })
    }

    /// Dates, size and the details called `names`, such as "System.Title".
    pub fn sheet(&self, path: PathBuf, names: Vec<&'static str>) -> io::Result<Running<Result<Sheet, &'static str>>> {
        let parts = self.0.clone();
        Running::start("preview sheet", move |events, cancel| {
            let sheet = parts.on_disk(path.clone(), &|| cancel.is_stopped()).and_then(|file| {
                let sheet = sheet(&file, &names).map_err(|error| error.code())?;
                // The dates of a copy say nothing about the file.
                Ok(if file == path { sheet } else { Sheet { created: None, modified: None, ..sheet } })
            });
            events.send(sheet);
        })
    }

    /// Reads the text in a picture. Drop the job to stop it.
    pub fn picture_text(&self, path: PathBuf) -> io::Result<Running<Result<PictureText, &'static str>>> {
        let parts = self.0.clone();
        Running::start("preview words", move |events, cancel| {
            let stopped = || cancel.is_stopped();
            let file = parts.on_disk(path, &stopped);
            events.send(file.and_then(|file| picture_text(&file, &stopped).map_err(|error| error.code())));
        })
    }

    /// Looks through a folder. Sends what is known a few times a second, and once at the end.
    pub fn inside(&self, folder: PathBuf) -> io::Result<Running<Inside>> {
        Running::start("preview folder", move |events, cancel| {
            let mut newest = Vec::new();
            let mut last = Instant::now();
            let sum = sum_up_and_see(&[folder], &|| cancel.is_stopped(), &mut |sum, file| {
                if let Some(file) = file {
                    keep_newest(&mut newest, &file);
                } else if last.elapsed() >= SHOW_EVERY {
                    last = Instant::now();
                    events.send(Inside { sum: *sum, newest: newest.clone(), is_done: false });
                }
            });
            if let Some(mut sum) = sum {
                // The folder itself is not inside.
                sum.folders = sum.folders.saturating_sub(1);
                events.send(Inside { sum, newest, is_done: true });
            }
        })
    }
}

fn bytes(path: &Path, at: u64, count: usize) -> Result<Bytes, MediaError> {
    let file = PreviewFile::open(path)?;
    let mut bytes = vec![0; count];
    let got = file.read_at(at, &mut bytes)?;
    bytes.truncate(got);
    Ok(Bytes { at, bytes, size: file.size() })
}

fn sheet(path: &Path, names: &[&str]) -> Result<Sheet, MediaError> {
    let file = fs::metadata(path)?;
    let known = match read_details(path, names) {
        // The file is there, only the part of Windows for this kind of file could not read it.
        Err(MediaError::Windows) => Vec::new(),
        read => read?,
    };
    let shown = |name: &&str| known.iter().find(|one| one.name == **name).map(|one| one.shown.clone());
    let details = names.iter().map(|name| shown(name).unwrap_or_default()).collect();
    Ok(Sheet { size: file.len(), created: file.created().ok(), modified: file.modified().ok(), details })
}

fn keep_newest(newest: &mut Vec<NewFile>, file: &Found) {
    let Some(modified) = file.modified else { return };
    let at = newest.partition_point(|other| other.modified >= modified);
    if at < NEWEST {
        newest.insert(at, NewFile { path: file.path(), size: file.size, modified });
        newest.truncate(NEWEST);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/media/closer.rs"]
mod tests;
