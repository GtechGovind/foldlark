//! Splits a large file into parts and joins them again. A checksum beside the parts tells whether all is right.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use backend_core::{
    items::{ItemKind, ItemPath},
    operations::{
        Step,
        checksums::{Expected, HashKind, read_list, write_list},
        journal::OperationKind,
        names::keep_both_name,
        split::{count_parts, part_name, part_number, whole_name},
    },
};
use backend_system::operations::{Hasher, OperationError, Progress};

use super::{look, save::write_new, work::Worker};

const PORTION: usize = 1024 * 1024;
const TELL_EVERY: Duration = Duration::from_millis(100);
/// Others may read and delete, but not write: a file that changes halfway would give parts of two files.
const NO_WRITERS: u32 = 1 | 4;
/// No list for one file is longer.
const LONGEST_LIST: u64 = 1024 * 1024;

type Reason = &'static str;

/// Files that are written now. Unless all of them are complete, none of them stays.
struct Made(Vec<PathBuf>);

impl Drop for Made {
    fn drop(&mut self) {
        // They were made here a moment ago, so nothing of the user is in them.
        self.0.iter().for_each(|path| _ = fs::remove_file(path));
    }
}

impl Worker<'_> {
    /// Writes parts of `size` bytes beside `item`, with the checksum of the whole file. `item` stays.
    pub fn split(&mut self, item: &Path, size: u64) {
        let paths = match parts_of(item, size) {
            Ok(paths) => paths,
            Err(code) => return self.fail(item, None, code),
        };
        self.write_files(item, &paths, |this, made| {
            let mut source = open(item)?;
            let total = source.metadata().map_err(reason)?.len();
            let mut copy = Copy::new(total)?;
            let (list, parts) = paths.split_last().ok_or("failed")?;
            for part in parts {
                let mut file = create(part, made)?;
                copy.run(this, &mut source, &mut file, size)?;
            }
            let hash = copy.finish(total)?;
            let name = PathBuf::from(item.file_name().unwrap_or_default());
            write_new(list, write_list([(hash.as_str(), name.as_path())]).as_bytes()).map_err(|error| error.code())?;
            made.0.push(list.clone());
            Ok(())
        });
    }

    /// Writes the whole file beside its parts, which stay. A file that is not what the checksum says is not kept.
    pub fn join(&mut self, first: &Path) {
        let (whole, parts) = match whole_of(first) {
            Ok(found) => found,
            Err(code) => return self.fail(first, None, code),
        };
        let expected = expected(&whole);
        let taken = |name: &str| !matches!(look::look(&whole.with_file_name(name)), Ok(None));
        let name = whole.file_name().unwrap_or_default().to_string_lossy();
        let target = if taken(&name) {
            whole.with_file_name(keep_both_name(&name, ItemKind::File, &taken))
        } else {
            whole.clone()
        };
        let kinds = expected.as_ref().map_or(vec![HashKind::Sha256], |expected| expected.kinds.clone());
        self.write_files(first, std::slice::from_ref(&target), |this, made| {
            let sources = parts.iter().map(|part| open(part)).collect::<Result<Vec<_>, _>>()?;
            let sizes: Vec<u64> = sources
                .iter()
                .map(|part| part.metadata().map(|data| data.len()))
                .collect::<Result<_, _>>()
                .map_err(reason)?;
            let total = sizes.iter().sum();
            let mut copy = Copy::with_kinds(total, &kinds)?;
            let mut file = create(&target, made)?;
            for (mut part, size) in sources.into_iter().zip(sizes) {
                copy.run(this, &mut part, &mut file, size)?;
            }
            let hashes = copy.finish_all(total)?;
            match &expected {
                Some(expected) if !hashes.contains(&expected.hash) => Err("wrong_checksum"),
                Some(_) => Ok(()),
                None => {
                    this.summary.unchecked = true;
                    Ok(())
                }
            }
        });
    }

    /// Runs `write`, which makes `paths`, as one entry of the undo history.
    fn write_files(
        &mut self,
        about: &Path,
        paths: &[PathBuf],
        write: impl FnOnce(&mut Self, &mut Made) -> Result<(), Reason>,
    ) {
        if !self.begin(OperationKind::New) {
            return;
        }
        let steps: Vec<_> = paths.iter().map(|path| Step::New { path: path.clone(), kind: ItemKind::File }).collect();
        let Some(ids) = self.plan(&steps) else { return };
        let mut made = Made(Vec::new());
        let written = write(self, &mut made);
        match written {
            Ok(()) if !self.talk.stopped() => {
                made.0.clear();
                for (id, step) in ids.iter().zip(&steps) {
                    self.mark(*id, step, None);
                }
                self.summary.done = 1;
                self.summary.made = paths.first().cloned();
            }
            written => {
                self.summary.unchecked = false;
                drop(made);
                self.forget(&ids);
                // The user stopped it, which is no failure.
                if let (Err(code), false) = (written, self.talk.cancelled()) {
                    self.fail(about, None, code);
                }
            }
        }
    }
}

/// Copies bytes, counts them for the user and for the checksum.
struct Copy {
    hashes: Vec<Hasher>,
    portion: Vec<u8>,
    now: Progress,
    told: Instant,
}

impl Copy {
    fn new(total: u64) -> Result<Self, Reason> {
        Self::with_kinds(total, &[HashKind::Sha256])
    }

    fn with_kinds(total: u64, kinds: &[HashKind]) -> Result<Self, Reason> {
        let hashes =
            kinds.iter().map(|kind| Hasher::new(*kind)).collect::<Result<_, _>>().map_err(|error| error.code())?;
        let now = Progress { items_total: 1, bytes_total: total, ..Progress::default() };
        Ok(Self { hashes, portion: vec![0; PORTION], now, told: Instant::now() })
    }

    /// Up to `most` bytes from one file to the other.
    fn run(&mut self, worker: &Worker, from: &mut File, to: &mut File, most: u64) -> Result<(), Reason> {
        let mut left = most;
        while left > 0 {
            if worker.talk.stopped() {
                return Err("cancelled");
            }
            let want = left.min(PORTION as u64) as usize;
            let got = match from.read(&mut self.portion[..want]) {
                Ok(0) => break,
                Ok(got) => got,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(reason(error)),
            };
            to.write_all(&self.portion[..got]).map_err(reason)?;
            for hash in &mut self.hashes {
                hash.add(&self.portion[..got]).map_err(|error| error.code())?;
            }
            left -= got as u64;
            self.now.bytes_done += got as u64;
            if self.told.elapsed() >= TELL_EVERY {
                self.told = Instant::now();
                worker.talk.progress(&self.now);
            }
        }
        Ok(())
    }

    fn finish(self, total: u64) -> Result<String, Reason> {
        self.finish_all(total)?.pop().ok_or("failed")
    }

    fn finish_all(self, total: u64) -> Result<Vec<String>, Reason> {
        if self.now.bytes_done != total {
            // It became shorter while it was read.
            return Err("changed");
        }
        self.hashes.into_iter().map(Hasher::finish).collect::<Result<_, _>>().map_err(|error| error.code())
    }
}

/// The parts that `item` gets, and at the end the list with its checksum. None of them may be there yet.
fn parts_of(item: &Path, size: u64) -> Result<Vec<PathBuf>, Reason> {
    let data = fs::metadata(item).map_err(reason)?;
    if !data.is_file() {
        return Err("not_a_file");
    }
    let count = count_parts(data.len(), size)?;
    let name = item.file_name().unwrap_or_default().to_str().ok_or("bad_name")?;
    let mut paths: Vec<_> = (1..=count).map(|number| item.with_file_name(part_name(name, number))).collect();
    paths.push(list_of(item));
    // Old parts between new ones would make a file that is neither of them.
    for path in &paths {
        if look::look(path).map_err(|error| error.code())?.is_some() {
            return Err("parts_exist");
        }
    }
    Ok(paths)
}

/// The whole file that `first` begins, and all its parts in their order.
fn whole_of(first: &Path) -> Result<(PathBuf, Vec<ItemPath>), Reason> {
    let name = first.file_name().unwrap_or_default().to_str().and_then(whole_name).ok_or("not_a_part")?;
    let folder = first.parent().unwrap_or(Path::new(""));
    let mut numbers: Vec<u64> = look::children(folder)
        .map_err(|error| error.code())?
        .iter()
        .filter_map(|other| part_number(name, other.to_str()?))
        .filter(|number| *number > 0)
        .collect();
    numbers.sort_unstable();
    if !numbers.iter().copied().eq(1..=numbers.len() as u64) {
        return Err("part_missing");
    }
    let parts = numbers.into_iter().map(|number| folder.join(part_name(name, number))).collect();
    Ok((folder.join(name), parts))
}

fn list_of(whole: &Path) -> PathBuf {
    let mut name = whole.file_name().unwrap_or_default().to_owned();
    name.push(".sha256");
    whole.with_file_name(name)
}

/// What the list beside the parts says about the whole file. Without one, nothing can be compared.
fn expected(whole: &Path) -> Option<Expected> {
    let list = list_of(whole);
    if fs::metadata(&list).ok()?.len() > LONGEST_LIST {
        return None;
    }
    let (found, _) = read_list(&fs::read_to_string(&list).ok()?, &list);
    let name = whole.file_name()?.to_string_lossy().to_lowercase();
    found.into_iter().find(|expected| expected.file.to_string_lossy().to_lowercase() == name)
}

fn open(path: &Path) -> Result<File, Reason> {
    if look::is_cloud_only(&fs::metadata(path).map_err(reason)?) {
        return Err("cloud_only");
    }
    OpenOptions::new().read(true).share_mode(NO_WRITERS).open(path).map_err(reason)
}

fn create(path: &Path, made: &mut Made) -> Result<File, Reason> {
    let file = OpenOptions::new().write(true).create_new(true).open(path).map_err(reason)?;
    made.0.push(path.to_owned());
    Ok(file)
}

fn reason(error: std::io::Error) -> Reason {
    OperationError::from(error).code()
}

#[cfg(test)]
#[path = "../../tests/unit/operations/split.rs"]
mod tests;
