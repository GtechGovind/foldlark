//! A folder as a zip file that is made while it is sent, so it needs no room on the disk.
//!
//! Nothing is packed smaller. That way the size is known before the first byte, and photos and films
//! would not get smaller anyway.

use std::{
    collections::{HashSet, VecDeque},
    fs,
    io::{self, Read},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Arc,
};

use backend_core::{items::ItemKind, operations::names::keep_both_name};

use super::{
    Code,
    crc::Crc,
    outgoing::{FileReader, open},
    zip_format::{Entry, dos_time, end},
};

const MOST_FILES: usize = 200_000;
const DEEPEST: usize = 100;

#[derive(Debug)]
pub struct Zip(Vec<Entry>);

impl Zip {
    /// What is in `folder`, without the folder itself.
    pub fn inside(folder: &Path, stopped: &dyn Fn() -> bool) -> Result<Self, Code> {
        let mut zip = Self(Vec::new());
        zip.add_folder(folder, String::new(), stopped)?;
        Ok(zip)
    }

    /// The files and folders themselves. Two from different places may have the same name.
    pub fn of(items: &[PathBuf], stopped: &dyn Fn() -> bool) -> Result<Self, Code> {
        let (mut zip, mut names) = (Self(Vec::new()), HashSet::new());
        for item in items {
            let mut name = item.file_name().ok_or("not_a_file")?.to_string_lossy().into_owned();
            if names.contains(&name.to_lowercase()) {
                let kind = if item.is_dir() { ItemKind::Folder } else { ItemKind::File };
                name = keep_both_name(&name, kind, &|name| names.contains(&name.to_lowercase()));
            }
            names.insert(name.to_lowercase());
            if let Some(inside) = zip.add(item, name)? {
                zip.add_folder(item, inside, stopped)?;
            }
        }
        Ok(zip)
    }

    /// Adds everything in `folder` below the name `before`.
    fn add_folder(&mut self, folder: &Path, before: String, stopped: &dyn Fn() -> bool) -> Result<(), Code> {
        let mut folders = VecDeque::from([(folder.to_owned(), before, 0)]);
        while let Some((folder, before, depth)) = folders.pop_front() {
            for entry in fs::read_dir(&folder).map_err(code)? {
                if stopped() {
                    return Err("stopped");
                }
                if depth > DEEPEST || self.0.len() > MOST_FILES {
                    return Err("too_many");
                }
                let entry = entry.map_err(code)?;
                let name = format!("{before}{}", entry.file_name().to_string_lossy());
                if let Some(inside) = self.add(&entry.path(), name)? {
                    folders.push_back((entry.path(), inside, depth + 1));
                }
            }
        }
        Ok(())
    }

    /// Adds one item. For a folder it gives the start of the names inside. Links are left out, because they can
    /// lead anywhere.
    fn add(&mut self, path: &Path, name: String) -> Result<Option<String>, Code> {
        let data = fs::symlink_metadata(path).map_err(code)?;
        if data.is_symlink() {
            return Ok(None);
        }
        // One more for the slash.
        if name.len() >= usize::from(u16::MAX) {
            return Err("name_too_long");
        }
        let changed = dos_time(data.last_write_time());
        let inside = data.is_dir().then(|| format!("{name}/"));
        // Opening finds out now what could not be read later.
        let size = if inside.is_some() { 0 } else { open(path)?.size() };
        self.0.push(Entry { path: path.into(), name: inside.clone().unwrap_or(name), size, changed });
        Ok(inside)
    }

    /// The size of the whole zip file.
    pub fn size(&self) -> u64 {
        let mut start = 0;
        let mut list = 0;
        for entry in &self.0 {
            list += entry.listed(0, start).len() as u64;
            start += entry.head().len() as u64 + entry.size + entry.tail(0).len() as u64;
        }
        start + list + end(self.0.len(), start, list).len() as u64
    }

    pub fn read(self: Arc<Self>) -> ZipReader {
        ZipReader {
            zip: self,
            next: 0,
            bytes: Vec::new(),
            given: 0,
            file: None,
            crc: Crc::new(),
            at: 0,
            list: Vec::new(),
            ended: false,
        }
    }
}

/// Makes the zip file piece by piece.
pub struct ZipReader {
    zip: Arc<Zip>,
    next: usize,
    /// Made and not given yet, from `given` on.
    bytes: Vec<u8>,
    given: usize,
    /// The file that is read now.
    file: Option<FileReader>,
    crc: Crc,
    /// Where in the zip file the entry `next` starts.
    at: u64,
    /// The list for the end.
    list: Vec<u8>,
    ended: bool,
}

impl Read for ZipReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        loop {
            if self.given < self.bytes.len() {
                let count = buffer.len().min(self.bytes.len() - self.given);
                buffer[..count].copy_from_slice(&self.bytes[self.given..][..count]);
                self.given += count;
                return Ok(count);
            }
            self.bytes.clear();
            self.given = 0;
            if let Some(file) = &mut self.file {
                let got = file.read(buffer)?;
                if got > 0 {
                    self.crc.add(&buffer[..got]);
                    return Ok(got);
                }
                self.file = None;
                self.close_entry();
                continue;
            }
            let Some(entry) = self.zip.0.get(self.next) else {
                if std::mem::replace(&mut self.ended, true) {
                    return Ok(0);
                }
                self.bytes = std::mem::take(&mut self.list);
                self.bytes.extend(end(self.next, self.at, self.bytes.len() as u64));
                continue;
            };
            self.bytes = entry.head();
            self.crc = Crc::new();
            if entry.is_folder() {
                self.close_entry();
            } else {
                let file = FileReader::open(&entry.path, 0, entry.size);
                self.file = Some(file.map_err(io::Error::other)?);
            }
        }
    }
}

impl ZipReader {
    fn close_entry(&mut self) {
        let entry = &self.zip.0[self.next];
        let crc = self.crc.value();
        let tail = entry.tail(crc);
        self.list.extend(entry.listed(crc, self.at));
        self.at += entry.head().len() as u64 + entry.size + tail.len() as u64;
        if entry.is_folder() {
            self.bytes.extend(tail);
        } else {
            self.bytes = tail;
        }
        self.next += 1;
    }
}

fn code(error: io::Error) -> Code {
    backend_system::media::MediaError::from(error).code()
}

#[cfg(test)]
#[path = "../../tests/unit/files/zip.rs"]
mod tests;
