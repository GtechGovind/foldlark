//! An archive that is cut into several files, read and written as if it were one.

use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use backend_system::folders::long_path;

use crate::error::{Code, io_code};

pub const PART_MISSING: &str = "archive_part_missing";

/// The files of the archive that `path` belongs to, in order.
pub fn find(path: &Path) -> Result<Vec<PathBuf>, Code> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let beside = |name: String| path.with_file_name(name);
    let small = name.to_ascii_lowercase();
    if let Some(start) = small.ends_with(".001").then(|| &name[..name.len() - 3]) {
        return numbered(1, |number| beside(format!("{start}{number:03}")));
    }
    if let Some(end) = small.strip_suffix(".rar").map(str::len) {
        let digits = small[..end].bytes().rev().take_while(u8::is_ascii_digit).count();
        let start = end - digits;
        if digits > 0 && small[..start].ends_with(".part") {
            return numbered(1, |number| beside(format!("{}{number:0digits$}{}", &name[..start], &name[end..])));
        }
        // The old way: a.rar, a.r00, a.r01 and so on until a.s00.
        let old = |number: u32| {
            let letter = char::from_u32('r' as u32 + number / 100).unwrap_or('z');
            beside(format!("{}{letter}{:02}", &name[..=end], number % 100))
        };
        if exists(&old(0)) {
            let mut all = vec![path.to_owned()];
            all.extend(numbered(0, old)?);
            return Ok(all);
        }
    }
    Ok(vec![path.to_owned()])
}

fn numbered(first: u32, part: impl Fn(u32) -> PathBuf) -> Result<Vec<PathBuf>, Code> {
    let found: Vec<_> = (first..).map(&part).take_while(|part| exists(part)).collect();
    // A later part shows that one between is gone. Without the last part nothing tells that.
    let next = first + found.len() as u32;
    if found.is_empty() || (next + 1..next + 4).any(|number| exists(&part(number))) {
        return Err(PART_MISSING);
    }
    Ok(found)
}

fn exists(path: &Path) -> bool {
    long_path(path).is_ok_and(|path| path.is_file())
}

/// Reads all parts as one long file.
pub struct Parts {
    /// Each file with the place of its end in the whole.
    files: Vec<(PathBuf, u64)>,
    open: Option<(usize, File)>,
    at: u64,
}

impl Parts {
    pub fn open(archive: &Path) -> Result<Self, Code> {
        let mut size = 0;
        let mut files = Vec::new();
        for path in find(archive)? {
            let path = long_path(&path).map_err(|_| "bad_name")?;
            size += fs::metadata(&path).map_err(|error| io_code(&error))?.len();
            files.push((path, size));
        }
        let mut parts = Self { files, open: None, at: 0 };
        // Says now when it may not be read.
        parts.read(&mut [0]).map_err(|error| io_code(&error))?;
        parts.at = 0;
        Ok(parts)
    }

    pub fn size(&self) -> u64 {
        self.files.last().map_or(0, |(_, end)| *end)
    }

    pub fn count(&self) -> usize {
        self.files.len()
    }
}

impl Read for Parts {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let Some(index) = self.files.iter().position(|(_, end)| self.at < *end) else { return Ok(0) };
        let (path, end) = &self.files[index];
        let start = index.checked_sub(1).map_or(0, |before| self.files[before].1);
        let file = match &mut self.open {
            Some((open, file)) if *open == index => file,
            open => &mut open.insert((index, File::open(path)?)).1,
        };
        if file.stream_position()? != self.at - start {
            file.seek(SeekFrom::Start(self.at - start))?;
        }
        let most = buffer.len().min(usize::try_from(end - self.at).unwrap_or(usize::MAX));
        let count = file.read(&mut buffer[..most])?;
        if count == 0 {
            // Someone made the file shorter meanwhile.
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.at += count as u64;
        Ok(count)
    }
}

impl Seek for Parts {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
            SeekFrom::End(by) => self.size().checked_add_signed(by),
        };
        self.at = at.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

/// Writes one new file, or several of `part_size`.
pub struct Output {
    path: PathBuf,
    part_size: Option<u64>,
    file: Option<File>,
    part: u32,
    in_part: u64,
}

impl Output {
    /// Fails when the file is there already.
    pub fn new(path: &Path, part_size: Option<u64>) -> Result<Self, Code> {
        let path = long_path(path).map_err(|_| "bad_name")?;
        let mut output = Self { path, part_size: part_size.filter(|size| *size > 0), file: None, part: 0, in_part: 0 };
        output.next_file().map_err(|error| io_code(&error))?;
        Ok(output)
    }

    fn next_file(&mut self) -> io::Result<()> {
        self.part += 1;
        self.in_part = 0;
        let mut path = self.path.clone().into_os_string();
        if self.part_size.is_some() {
            path.push(format!(".{:03}", self.part));
        }
        self.file = Some(File::create_new(path)?);
        Ok(())
    }

    /// Waits until everything is really on the disk.
    pub fn finish(self) -> io::Result<()> {
        self.file.map_or(Ok(()), |file| file.sync_all())
    }
}

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.part_size.is_some_and(|size| self.in_part >= size) {
            if let Some(file) = &self.file {
                file.sync_all()?;
            }
            self.next_file()?;
        }
        let room = self.part_size.map_or(u64::MAX, |size| size - self.in_part);
        let most = bytes.len().min(usize::try_from(room).unwrap_or(usize::MAX));
        let Some(file) = &mut self.file else { return Err(io::ErrorKind::BrokenPipe.into()) };
        let count = file.write(&bytes[..most])?;
        self.in_part += count as u64;
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/parts.rs"]
mod tests;
