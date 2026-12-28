//! Puts files and folders into an archive.

use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use backend_system::folders::long_path;
use plugin_api::archives::{Added, Done, How, Source};

use crate::{
    error::{Code, io_code},
    list::LINK,
    talk::Talk,
    writer::Writer,
};

/// The file changed while it was read.
const CHANGED: Code = "changed";

/// One entry to write.
struct Found {
    /// `None` for something empty.
    path: Option<PathBuf>,
    name: String,
    folder: bool,
    size: u64,
    modified: SystemTime,
}

pub fn pack(items: &[Added], to: &Path, how: &How, talk: &Talk) -> Result<Done, Code> {
    let found = Items::find(items, to, talk)?;
    talk.expect(found.files(), found.bytes());
    let mut writer = Writer::create(to, how, talk)?;
    let done = found.write(&mut writer, talk)?;
    writer.finish()?;
    Ok(done)
}

/// Everything that will be packed, with what is inside of folders.
pub struct Items(Vec<Found>);

impl Items {
    /// Looks for all files first, to know how much there is. Leaves out the folder of the new archive itself.
    pub fn find(items: &[Added], new_archive: &Path, talk: &Talk) -> Result<Self, Code> {
        let own = new_archive.parent().and_then(|folder| long_path(folder).ok());
        let mut found = Vec::new();
        for item in items {
            let empty =
                |folder| Found { path: None, name: item.to.clone(), folder, size: 0, modified: SystemTime::now() };
            match &item.from {
                Source::EmptyFile => found.push(empty(false)),
                Source::EmptyFolder => found.push(empty(true)),
                Source::Disk(path) => {
                    let path = long_path(path).map_err(|_| "bad_name")?;
                    let mut waiting = vec![(path, item.to.clone())];
                    while let Some((path, name)) = waiting.pop() {
                        talk.tick()?;
                        if own.as_ref() == Some(&path) {
                            continue;
                        }
                        if let Err(code) = look(path, &name, &mut found, &mut waiting) {
                            talk.left_out(&name, code)?;
                        }
                    }
                }
            }
        }
        Ok(Self(found))
    }

    pub fn files(&self) -> u64 {
        self.0.iter().filter(|found| !found.folder).count() as u64
    }

    pub fn bytes(&self) -> u64 {
        self.0.iter().map(|found| found.size).sum()
    }

    /// Writes all of them. Files that cannot be read are told and left out.
    pub fn write(&self, writer: &mut Writer, talk: &Talk) -> Result<Done, Code> {
        let mut done = Done::default();
        let mut buffer = vec![0; crate::BUFFER];
        for found in &self.0 {
            talk.tick()?;
            let opened = found.path.as_ref().filter(|_| !found.folder).map(|path| {
                let file = File::open(path)?;
                let data = file.metadata()?;
                io::Result::Ok((file, data))
            });
            let (file, size, modified) = match opened {
                None => (None, 0, found.modified),
                Some(Ok((file, data))) => (Some(file), data.len(), data.modified().unwrap_or(found.modified)),
                Some(Err(error)) => {
                    talk.left_out(&found.name, io_code(&error))?;
                    continue;
                }
            };
            writer.begin(&found.name, found.folder, size, seconds(modified))?;
            if let Some(file) = file
                && let Err(code) = copy(file, size, writer, &mut buffer, talk)?
            {
                talk.left_out(&found.name, code)?;
            }
            writer.end_entry()?;
            if !found.folder {
                done.files += 1;
                done.bytes += size;
                talk.item_done();
            }
        }
        Ok(done)
    }
}

/// Notes one item, and what is inside of it for later.
fn look(path: PathBuf, name: &str, found: &mut Vec<Found>, waiting: &mut Vec<(PathBuf, String)>) -> Result<(), Code> {
    let data = fs::symlink_metadata(&path).map_err(|error| io_code(&error))?;
    // What a link leads to is not a part of the folder, and may lead back into it.
    if data.is_symlink() {
        return Err(LINK);
    }
    let folder = data.is_dir();
    let mut inside = Vec::new();
    if folder {
        for entry in fs::read_dir(&path).map_err(|error| io_code(&error))? {
            let entry = entry.map_err(|error| io_code(&error))?;
            let own = entry.file_name().into_string().map_err(|_| "bad_name")?;
            inside.push((entry.path(), format!("{name}/{own}")));
        }
        // They are taken from the end, so this gives them by name.
        inside.sort_by(|(one, _), (other, _)| other.cmp(one));
    }
    found.push(Found {
        path: Some(path),
        name: name.into(),
        folder,
        size: if folder { 0 } else { data.len() },
        modified: data.modified().unwrap_or(UNIX_EPOCH),
    });
    waiting.extend(inside);
    Ok(())
}

/// The outer error ends all the work, the inner one is about this file only.
///
/// Exactly `size` bytes are written, because the archive has already been told so.
fn copy(
    mut file: File,
    size: u64,
    writer: &mut Writer,
    buffer: &mut [u8],
    talk: &Talk,
) -> Result<Result<(), Code>, Code> {
    let (mut left, mut problem) = (size, Ok(()));
    while left > 0 {
        let most = buffer.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        let count = match file.read(&mut buffer[..most]) {
            Ok(count) if count > 0 => count,
            other => {
                problem = Err(other.map_or_else(|error| io_code(&error), |_| CHANGED));
                buffer[..most].fill(0);
                most
            }
        };
        writer.write_data(&buffer[..count])?;
        left -= count as u64;
        talk.moved(count as u64);
        talk.tick()?;
    }
    Ok(problem)
}

fn seconds(date: SystemTime) -> (i64, u32) {
    match date.duration_since(UNIX_EPOCH) {
        Ok(since) => (since.as_secs().cast_signed(), since.subsec_nanos()),
        Err(before) => (-before.duration().as_secs().cast_signed(), 0),
    }
}
