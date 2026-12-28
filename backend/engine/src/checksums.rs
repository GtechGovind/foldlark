//! Makes checksums of files and compares files with a list of them.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub use backend_core::operations::checksums::{HashKind, is_hash, list_folder, list_kind, write_list};
use backend_core::{
    items::ItemPath,
    logs::{Job, events},
    operations::checksums::{Expected, read_list},
    preview::to_text,
};
use backend_system::{
    media::PreviewFile,
    operations::{HashError, hash_file},
};

use crate::{Cancel, Events, Running, files::Files};

/// A longer list is no list of checksums.
const LONGEST_LIST: u64 = 64 * 1024 * 1024;
const TELL_EVERY: Duration = Duration::from_millis(100);

/// One file whose checksum is made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SumFile {
    pub path: ItemPath,
    /// From the folder the items or the list are in.
    pub name: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SumEvent {
    /// Comes first: all files, their bytes, and how many lines of the list say nothing we know.
    Files { files: Vec<SumFile>, bytes: u64, other_lines: usize },
    /// Bytes that are read.
    Progress(u64),
    /// The file with this number is ready.
    Sum(usize, Sum),
    /// The files or the list cannot be read at all.
    Failed(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sum {
    /// In small letters.
    Made(String),
    /// The file is as the list says.
    Right(String),
    Wrong(String),
    /// Why there is no checksum. Never a doubtful one.
    None(&'static str),
}

impl Files {
    /// The checksum of every file among `items`, also inside folders. Ends after the last one.
    pub fn make_checksums(&self, items: Vec<ItemPath>, kind: HashKind) -> io::Result<Running<SumEvent>> {
        Running::start("checksums", move |events, cancel| {
            let job = Job::start(events::CHECKSUM_RUN);
            let files = files_of(&items, cancel);
            let expected = vec![None; files.len()];
            finish(job, run(files, &expected, kind, 0, events, cancel));
        })
    }

    /// Compares the files that `list` names with their checksums there.
    pub fn check_checksums(&self, list: ItemPath) -> io::Result<Running<SumEvent>> {
        Running::start("checksums", move |events, cancel| {
            let job = Job::start(events::CHECKSUM_RUN);
            let (expected, other_lines) = match read(&list) {
                Ok(found) => found,
                Err(code) => {
                    events.send(SumEvent::Failed(code));
                    return job.failed(code);
                }
            };
            let folder = list.parent().unwrap_or(Path::new(""));
            let file = |expected: &Expected| SumFile { path: folder.join(&expected.file), name: expected.file.clone() };
            let files = expected.iter().map(file).collect();
            let expected: Vec<_> = expected.into_iter().map(Some).collect();
            finish(job, run(files, &expected, HashKind::default(), other_lines, events, cancel));
        })
    }
}

/// `None` when the user stopped it. Dropping the job says so in the log.
fn finish(job: Job, done: Option<usize>) {
    if let Some(done) = done {
        job.done(Some(done as u64));
    }
}

fn read(list: &Path) -> Result<(Vec<Expected>, usize), &'static str> {
    let file = PreviewFile::open(list).map_err(|error| error.code())?;
    if file.size() > LONGEST_LIST {
        return Err("too_large");
    }
    let mut bytes = vec![0; file.size() as usize];
    let got = file.read_at(0, &mut bytes).map_err(|_| "read_failed")?;
    let (found, others) = read_list(&to_text(&bytes[..got]).ok_or("no_checksums")?, list);
    if found.is_empty() { Err("no_checksums") } else { Ok((found, others)) }
}

/// All files with their names below the folder of all items, in a steady order. Links to other folders are not followed.
fn files_of(items: &[ItemPath], cancel: &Cancel) -> Vec<SumFile> {
    let mut files = Vec::new();
    let base = list_folder(items).unwrap_or(Path::new(""));
    for item in items {
        let mut open = vec![item.clone()];
        while let Some(path) = open.pop().filter(|_| !cancel.is_stopped()) {
            if fs::symlink_metadata(&path).is_ok_and(|data| data.is_dir()) {
                // A folder that cannot be read stays in the list, and its line says why.
                if let Ok(entries) = fs::read_dir(&path) {
                    let mut inside: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
                    inside.sort_by(|a, b| b.cmp(a));
                    open.extend(inside);
                    continue;
                }
            }
            let name = path.strip_prefix(base).unwrap_or(&path).to_owned();
            files.push(SumFile { path, name });
        }
    }
    files
}

fn run(
    files: Vec<SumFile>,
    expected: &[Option<Expected>],
    kind: HashKind,
    other_lines: usize,
    events: &Events<SumEvent>,
    cancel: &Cancel,
) -> Option<usize> {
    let sizes: Vec<u64> = files.iter().map(|file| fs::metadata(&file.path).map_or(0, |data| data.len())).collect();
    let bytes = sizes.iter().sum();
    events.send(SumEvent::Files { files: files.clone(), bytes, other_lines });
    let (mut before, mut told) = (0, Instant::now());
    for (at, (file, expected)) in files.iter().zip(expected).enumerate() {
        let mut here = 0;
        let mut heard = |got| {
            here += got;
            if told.elapsed() >= TELL_EVERY {
                told = Instant::now();
                events.send(SumEvent::Progress(before + here));
            }
            !cancel.is_stopped()
        };
        let sum = match expected {
            None => hash_file(&file.path, &[kind], &mut heard).map(|mut hashes| Sum::Made(hashes.swap_remove(0))),
            Some(expected) => hash_file(&file.path, &expected.kinds, &mut heard).map(|mut hashes| {
                let is_right = hashes.contains(&expected.hash);
                if is_right { Sum::Right(expected.hash.clone()) } else { Sum::Wrong(hashes.swap_remove(0)) }
            }),
        };
        if cancel.is_stopped() {
            return None;
        }
        before += sizes[at];
        events.send(SumEvent::Sum(at, sum.unwrap_or_else(|error: HashError| Sum::None(error.code()))));
    }
    Some(files.len())
}

#[cfg(test)]
#[path = "../tests/unit/checksums.rs"]
mod tests;
