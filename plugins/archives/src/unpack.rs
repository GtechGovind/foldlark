//! Writes what is in an archive into an empty folder.
//!
//! Nothing is ever replaced, and no link is ever made, so no entry can reach a place outside of the folder.

use std::{
    collections::HashSet,
    fs::{self, File, FileTimes, OpenOptions},
    io::{self, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use backend_core::items::ItemKind;
use backend_system::folders::long_path;
use plugin_api::archives::{Done, Password};
use windows::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;

use crate::{
    error::{Code, DISC_ONLY, NEEDS_PASSWORD, io_code, stops_all},
    guard::Guard,
    list::{LINK, file_name, identify, is_damage},
    mark::Mark,
    names::{self, Names},
    reader::{Item, Kind, Reader},
    talk::Talk,
};

/// Links that point to links are followed this often.
const LINKS_DEEP: usize = 8;

/// Which entries, and where from.
pub struct Wanted {
    /// Lower case, for looking them up. All when `None`.
    only: Option<HashSet<String>>,
    inside: String,
}

impl Wanted {
    pub fn new(only: Option<Vec<String>>, inside: String) -> Self {
        Self { only: only.map(|only| only.iter().map(|name| names::key(name)).collect()), inside }
    }

    /// The new name of an entry, or `None` when it is not wanted.
    fn place<'a>(&self, name: &'a str) -> Option<&'a str> {
        let place = names::below(name, &self.inside).filter(|place| !place.is_empty())?;
        let Some(only) = &self.only else { return Some(place) };
        let key = names::key(name);
        let mut above = key.as_str();
        while !above.is_empty() {
            if only.contains(above) {
                return Some(place);
            }
            above = names::split(above).0;
        }
        None
    }
}

struct Unpack<'a> {
    /// In the long form, where Windows takes every name as it is.
    to: PathBuf,
    wanted: &'a Wanted,
    guard: Guard,
    mark: Option<Mark>,
    talk: &'a Talk<'a>,
    buffer: Vec<u8>,
    /// Where each link would be, and where it points.
    links: Vec<(String, String)>,
    /// Their dates are set last, because a new file changes the date of its folder.
    folders: Vec<(PathBuf, SystemTime)>,
    done: Done,
}

pub fn unpack(
    archive: &Path,
    wanted: &Wanted,
    to: &Path,
    password: Option<&Password>,
    allow_large: bool,
    talk: &Talk,
) -> Result<Done, Code> {
    let size = Reader::open(archive, None, talk)?.size();
    let mut guard = Guard::new(to, size, allow_large);
    measure(archive, wanted, password, &mut guard, talk)?;
    let mut work = Unpack {
        to: long_path(to).map_err(|_| "bad_name")?,
        wanted,
        guard,
        mark: Mark::of(archive)?,
        talk,
        buffer: vec![0; crate::BUFFER],
        links: Vec::new(),
        folders: Vec::new(),
        done: Done::default(),
    };
    let mut reader = Reader::open(archive, password, talk)?;
    let mut names = Names::default();
    loop {
        match reader.next_item() {
            Ok(Some(item)) => work.item(&mut reader, &item, &mut names)?,
            Ok(None) => break,
            // What is here already may be all that can be saved.
            Err(code) if work.done.files > 0 && is_damage(code) => {
                talk.left_out(&file_name(archive), code)?;
                break;
            }
            Err(code) => return Err(code),
        }
    }
    work.copy_links()?;
    for (folder, modified) in work.folders.iter().rev() {
        // A wrong date on a folder is not worth a message.
        let _ = set_date(folder, *modified);
    }
    work.done.bytes = work.guard.written();
    Ok(work.done)
}

/// Finds out what the archive will need before anything is written.
///
/// Not when the whole archive is packed as one, such as a `.tar.gz`: that would mean to unpack it twice.
fn measure(
    archive: &Path,
    wanted: &Wanted,
    password: Option<&Password>,
    guard: &mut Guard,
    talk: &Talk,
) -> Result<(), Code> {
    let mut reader = Reader::open(archive, password, talk)?;
    let mut names = Names::default();
    let (mut files, mut all_files, mut bytes) = (0, 0, 0_u64);
    while let Some(item) = reader.next_item()? {
        if reader.filter() != 0 {
            talk.restart();
            return Ok(());
        }
        all_files += 1;
        let Ok(Some((name, kind))) = identify(&item, &mut names) else { continue };
        if wanted.place(&name).is_none() || kind == ItemKind::Folder {
            continue;
        }
        if item.locked && password.is_none() {
            return Err(NEEDS_PASSWORD);
        }
        files += 1;
        bytes = bytes.saturating_add(item.size.unwrap_or(0));
    }
    if reader.is_disc_only(all_files) {
        return Err(DISC_ONLY);
    }
    guard.announce(bytes)?;
    talk.expect(files, bytes);
    Ok(())
}

impl Unpack<'_> {
    fn item(&mut self, reader: &mut Reader, item: &Item, names: &mut Names) -> Result<(), Code> {
        self.talk.tick()?;
        let (name, kind) = match identify(item, names) {
            Ok(Some(named)) => named,
            Ok(None) => return Ok(()),
            // Someone who takes out one folder does not care about the rest.
            Err(_) if self.wanted.only.is_some() || !self.wanted.inside.is_empty() => return Ok(()),
            Err(code) => return self.talk.left_out(&item.name, code),
        };
        let Some(place) = self.wanted.place(&name) else { return Ok(()) };
        let path = self.path(place);
        let result = match &item.kind {
            Kind::Folder => {
                let made = fs::create_dir_all(&path).map_err(|error| io_code(&error));
                self.folders.extend(item.modified.map(|modified| (path, date(modified))));
                made
            }
            Kind::Link(target) => {
                self.links.push((name, target.clone()));
                return Ok(());
            }
            Kind::SameAs(other) => match names::clean(other).ok().as_deref().and_then(|name| self.wanted.place(name)) {
                Some(other) => self.copy(&self.path(other), &path),
                None => Err(LINK),
            },
            _ => self.file(reader, &path, item.modified),
        };
        self.count(&item.name, kind, result)
    }

    /// Counts one entry that is done, or tells about it. Only what would hit every other entry ends the work.
    fn count(&mut self, name: &str, kind: ItemKind, result: Result<(), Code>) -> Result<(), Code> {
        match result {
            Ok(()) => {
                if kind == ItemKind::File {
                    self.done.files += 1;
                    self.talk.item_done();
                }
                Ok(())
            }
            Err(code) if stops_all(code) || (code.starts_with("archive_") && !is_damage(code) && code != LINK) => {
                Err(code)
            }
            Err(code) => self.talk.left_out(name, code),
        }
    }

    fn path(&self, place: &str) -> PathBuf {
        let mut path = self.to.clone();
        path.extend(place.split('/'));
        path
    }

    fn file(&mut self, reader: &mut Reader, path: &Path, modified: Option<(i64, u32)>) -> Result<(), Code> {
        let mut file = new_file(path).map_err(|error| io_code(&error))?;
        let written = self.fill(reader, &mut file);
        if written.is_err() {
            drop(file);
            // Half a file looks like a whole one. When it stays, the caller still removes the folder.
            let _ = fs::remove_file(path);
            return written;
        }
        let finish = || {
            if let Some(mark) = &self.mark {
                mark.put_on(path)?;
            }
            // Last, because writing the mark changes the date.
            modified.map_or(Ok(()), |modified| file.set_modified(date(modified)))
        };
        finish().map_err(|error| io_code(&error))
    }

    fn fill(&mut self, reader: &mut Reader, file: &mut File) -> Result<(), Code> {
        loop {
            let count = reader.read_data(&mut self.buffer)?;
            if count == 0 {
                return Ok(());
            }
            self.guard.write(count as u64)?;
            file.write_all(&self.buffer[..count]).map_err(|error| io_code(&error))?;
            self.talk.moved(count as u64);
            self.talk.tick()?;
        }
    }

    /// Copies a file that was unpacked before. Its mark goes with it.
    fn copy(&mut self, from: &Path, to: &Path) -> Result<(), Code> {
        let size = fs::symlink_metadata(from).ok().filter(fs::Metadata::is_file).ok_or(LINK)?.len();
        self.guard.write(size)?;
        // Makes the folder, and fails when the name is taken.
        drop(new_file(to).map_err(|error| io_code(&error))?);
        fs::copy(from, to).map(drop).map_err(|error| io_code(&error))
    }

    /// A link becomes a copy of the file it points to, when that is one of ours. Links themselves need special
    /// rights on Windows, and could lead anywhere.
    fn copy_links(&mut self) -> Result<(), Code> {
        for _ in 0..LINKS_DEEP {
            for (name, target) in std::mem::take(&mut self.links) {
                self.talk.tick()?;
                let from = resolve(&name, &target).and_then(|target| Some(self.path(self.wanted.place(&target)?)));
                match (from, self.wanted.place(&name)) {
                    (Some(from), Some(place)) if from.is_file() => {
                        let result = self.copy(&from, &self.path(place));
                        self.count(&name, ItemKind::File, result)?;
                    }
                    _ => self.links.push((name, target)),
                }
            }
        }
        for (name, _) in std::mem::take(&mut self.links) {
            self.talk.left_out(&name, LINK)?;
        }
        Ok(())
    }
}

/// Where a link called `name` points, inside the archive. `None` when it leads out.
fn resolve(name: &str, target: &str) -> Option<String> {
    if target.starts_with(['/', '\\']) || target.contains(':') {
        return None;
    }
    let mut parts: Vec<&str> = names::split(name).0.split('/').filter(|part| !part.is_empty()).collect();
    for part in target.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => _ = parts.pop()?,
            part => parts.push(part),
        }
    }
    names::clean(&parts.join("/")).ok().filter(|name| !name.is_empty())
}

/// Makes a file that is not there yet, and its folder.
fn new_file(path: &Path) -> io::Result<File> {
    match File::create_new(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(path.parent().unwrap_or(path))?;
            File::create_new(path)
        }
        result => result,
    }
}

fn date((seconds, nanos): (i64, u32)) -> SystemTime {
    let distance = Duration::from_secs(seconds.unsigned_abs());
    let whole = if seconds < 0 { UNIX_EPOCH.checked_sub(distance) } else { UNIX_EPOCH.checked_add(distance) };
    whole.and_then(|date| date.checked_add(Duration::from_nanos(nanos.into()))).unwrap_or(UNIX_EPOCH)
}

fn set_date(folder: &Path, modified: SystemTime) -> io::Result<()> {
    let folder = OpenOptions::new().write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(folder)?;
    folder.set_times(FileTimes::new().set_modified(modified))
}

#[cfg(test)]
#[path = "../tests/unit/unpack.rs"]
mod tests;
