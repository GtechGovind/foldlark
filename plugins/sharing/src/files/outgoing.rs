//! What is sent: files as they are, and each folder as one zip file.

use std::{
    fs,
    io::{self, Read},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Arc,
};

use backend_system::media::{MediaError, PreviewFile};

use super::{Code, Token, zip::Zip};
use crate::crypto::hmac;

/// More would only fill the phone's screen. A folder with any number of files counts as one.
const MOST: usize = 1000;

/// One file as the other side gets it.
#[derive(Clone, Debug)]
pub struct Outgoing {
    pub name: String,
    pub size: u64,
    what: What,
}

#[derive(Clone, Debug)]
enum What {
    File(PathBuf),
    Folder(Arc<Zip>),
}

/// Everything together as one zip file.
pub fn all_in_one(items: &[PathBuf], name: &str, stopped: &dyn Fn() -> bool) -> Result<Outgoing, Code> {
    let zip = Zip::of(items, stopped)?;
    Ok(Outgoing { name: name.into(), size: zip.size(), what: What::Folder(Arc::new(zip)) })
}

/// Gets files and folders ready. Fails when one of them cannot be sent whole, before anything is sent.
pub fn look(items: &[PathBuf], stopped: &dyn Fn() -> bool) -> Result<Vec<Outgoing>, Code> {
    if items.len() > MOST {
        return Err("too_many");
    }
    items
        .iter()
        .map(|item| {
            let name = item.file_name().ok_or("not_a_file")?.to_string_lossy().into_owned();
            if item.is_dir() {
                let zip = Zip::inside(item, stopped)?;
                Ok(Outgoing { name: format!("{name}.zip"), size: zip.size(), what: What::Folder(Arc::new(zip)) })
            } else {
                Ok(Outgoing { name, size: open(item)?.size(), what: What::File(item.clone()) })
            }
        })
        .collect()
}

pub fn total(files: &[Outgoing]) -> u64 {
    files.iter().map(|file| file.size).sum()
}

impl Outgoing {
    /// Gives exactly [`Self::size`] bytes, or an error when the file has become shorter.
    pub fn open(&self) -> Result<Box<dyn Read + Send>, Code> {
        Ok(match &self.what {
            What::File(path) => Box::new(FileReader::open(path, 0, self.size)?),
            What::Folder(zip) => Box::new(zip.clone().read()),
        })
    }

    /// The same for the same file and the same device, until the file is changed. `key` keeps others from guessing it.
    /// A folder has none, because it cannot start in the middle.
    pub fn token(&self, key: &[u8], device: &str) -> Option<Token> {
        let What::File(path) = &self.what else { return None };
        let changed = fs::metadata(path).ok()?.last_write_time();
        // Zeros keep the two texts apart.
        let start = [self.size.to_le_bytes(), changed.to_le_bytes()].concat();
        let about = [&start, device.as_bytes(), &[0], path.as_os_str().as_encoded_bytes()].concat();
        hmac(key, &about).ok()?.first_chunk().copied()
    }

    /// Whether [`Self::open_at`] works.
    pub fn can_start_anywhere(&self) -> bool {
        matches!(self.what, What::File(_))
    }

    /// The same from the middle, which the other side asks for after a break. A folder cannot do that.
    pub fn open_at(&self, start: u64) -> Option<Result<Box<dyn Read + Send>, Code>> {
        let What::File(path) = &self.what else { return None };
        Some(FileReader::open(path, start, self.size).map(|reader| Box::new(reader) as _))
    }
}

/// Reads up to a size that was promised.
pub struct FileReader {
    file: PreviewFile,
    at: u64,
    end: u64,
}

impl FileReader {
    pub fn open(path: &Path, at: u64, end: u64) -> Result<Self, Code> {
        Ok(Self { file: open(path)?, at, end })
    }
}

impl Read for FileReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let room = buffer.len().min(usize::try_from(self.end - self.at).unwrap_or(usize::MAX));
        let got = self.file.read_at(self.at, &mut buffer[..room])?;
        if got == 0 && room > 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.at += got as u64;
        Ok(got)
    }
}

/// A file that is only in the cloud is not downloaded.
pub fn open(path: &Path) -> Result<PreviewFile, Code> {
    PreviewFile::open(path).map_err(|error| MediaError::code(&error))
}

#[cfg(test)]
#[path = "../../tests/unit/files/outgoing.rs"]
mod tests;
