//! The list of all files that Git knows, with how each one looked when Git last read it.

use std::{
    collections::HashMap,
    fs, io,
    ops::Range,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::SystemTime,
};

use backend_system::security::hash::Kind;

use super::{DAMAGED, Problem, Repository, UNKNOWN};

/// Far more than any project has. It keeps every position below four bytes.
const LARGEST: u64 = 1 << 30;
const HEAD: usize = 12;
/// Times, numbers and sizes in front of the name of the contents.
const FACTS: usize = 40;
/// Projects whose list stays in memory for the next question.
const KEPT: usize = 2;

/// One file.
#[derive(Clone, Copy, Debug, Default)]
pub struct Entry {
    name: (u32, u32),
    id: u32,
    /// When it was changed.
    pub seconds: u32,
    pub nanos: u32,
    /// The lowest four bytes of the size.
    pub size: u32,
    pub mode: u32,
    /// 0, or which of the versions that somebody has to join.
    pub stage: u8,
    /// Left out of this copy on purpose, or never to be looked at.
    pub is_skipped: bool,
    /// Only announced with `git add -N`.
    pub is_announced: bool,
}

impl Entry {
    /// Another repository inside this one.
    pub fn is_repository(&self) -> bool {
        self.mode == 0o160_000
    }

    pub fn is_link(&self) -> bool {
        self.mode == 0o120_000
    }

    /// A folder that was left out as a whole.
    pub fn is_left_out_folder(&self) -> bool {
        self.mode == 0o40_000
    }
}

pub struct Index {
    bytes: Vec<u8>,
    names: Vec<u8>,
    /// Sorted by name, byte by byte.
    entries: Vec<Entry>,
    /// Positions of files with several versions.
    conflicts: Vec<u32>,
    /// Folders in which nothing was chosen since a commit, and what they are called in the store.
    folders: HashMap<Vec<u8>, u32>,
    id_size: usize,
    /// When Git wrote the list. A file that was changed later may look the same and still be another.
    written: (u32, u32),
}

impl Index {
    /// Without a file nothing was added yet.
    pub fn read(repository: &Repository) -> Result<Self, Problem> {
        let path = repository.own.join("index");
        let bytes = match fs::metadata(&path) {
            Ok(data) if data.len() > LARGEST => return Err("too_big"),
            Ok(_) => fs::read(&path).map_err(|_| DAMAGED)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(_) => return Err("access_denied"),
        };
        let written = fs::metadata(&path).ok().and_then(|data| data.modified().ok()).map_or((0, 0), split_time);
        Self::parse(bytes, repository.hash, written)
    }

    pub fn parse(bytes: Vec<u8>, hash: Kind, written: (u32, u32)) -> Result<Self, Problem> {
        let mut index = Self {
            names: Vec::with_capacity(bytes.len() / 2),
            entries: Vec::new(),
            conflicts: Vec::new(),
            folders: HashMap::new(),
            id_size: hash.size(),
            written,
            bytes,
        };
        if index.bytes.is_empty() {
            return Ok(index);
        }
        if !index.bytes.starts_with(b"DIRC") {
            return Err(DAMAGED);
        }
        let version = index.number(4)?;
        if !(2..=4).contains(&version) {
            return Err(UNKNOWN);
        }
        let count = index.number(8)? as usize;
        // The number is only a claim until the entries are really there.
        index.entries.reserve(count.min(index.bytes.len() / (FACTS + index.id_size)));
        let mut at = HEAD;
        for _ in 0..count {
            at = index.read_entry(at, version)?;
        }
        index.read_more(at)?;
        Ok(index)
    }

    fn read_entry(&mut self, start: usize, version: u32) -> Result<usize, Problem> {
        let field = |at: usize| self.number(start + at * 4);
        let id = start + FACTS;
        let mut at = id + self.id_size;
        let short = |at: usize| Some(u16::from_be_bytes(self.bytes.get(at..at + 2)?.try_into().ok()?));
        let flags = short(at).ok_or(DAMAGED)?;
        at += 2;
        let more = if flags & 0x4000 != 0 && version >= 3 {
            at += 2;
            short(at - 2).ok_or(DAMAGED)?
        } else {
            0
        };
        let mut entry = Entry {
            seconds: field(2)?,
            nanos: field(3)?,
            mode: field(6)?,
            size: field(9)?,
            id: id as u32,
            stage: (flags >> 12 & 3) as u8,
            is_skipped: flags & 0x8000 != 0 || more & 0x4000 != 0,
            is_announced: more & 0x2000 != 0,
            name: (0, 0),
        };
        let begin = self.names.len();
        if version == 4 {
            // Only what differs from the name before is written.
            let cut = back(&self.bytes, &mut at).ok_or(DAMAGED)?;
            let (from, length) = self.entries.last().map_or((0, 0), |last| last.name);
            let kept = (length as usize).checked_sub(cut).ok_or(DAMAGED)?;
            self.names.extend_from_within(from as usize..from as usize + kept);
        }
        let rest = self.bytes.get(at..).ok_or(DAMAGED)?;
        let length = rest.iter().position(|byte| *byte == 0).ok_or(DAMAGED)?;
        self.names.extend_from_slice(&rest[..length]);
        entry.name = (begin as u32, (self.names.len() - begin) as u32);
        // Looking things up relies on the order.
        let is_after = |last: &Entry| (self.name(last), last.stage) < (self.name(&entry), entry.stage);
        if self.entries.last().is_some_and(|last| !is_after(last)) || entry.name.1 == 0 {
            return Err(DAMAGED);
        }
        if entry.stage > 0 {
            self.conflicts.push(self.entries.len() as u32);
        }
        self.entries.push(entry);
        at += length;
        Ok(if version == 4 { at + 1 } else { start + ((at - start + 8) & !7) })
    }

    /// What follows the files. Parts with a small first letter must be understood.
    fn read_more(&mut self, mut at: usize) -> Result<(), Problem> {
        while at + 8 + self.id_size <= self.bytes.len() {
            let size = self.number(at + 4)? as usize;
            let part = at + 8..(at + 8).checked_add(size).filter(|end| *end <= self.bytes.len()).ok_or(DAMAGED)?;
            match &self.bytes[at..at + 4] {
                b"TREE" => self.read_folders(part.clone()).ok_or(DAMAGED)?,
                // Folders that were left out as a whole. They are entries of their own.
                b"sdir" => {}
                name if name[0].is_ascii_lowercase() => return Err(UNKNOWN),
                _ => {}
            }
            at = part.end;
        }
        Ok(())
    }

    fn read_folders(&mut self, part: Range<usize>) -> Option<()> {
        // The path of each open folder, and how many folders inside it still come.
        let mut open: Vec<(Vec<u8>, usize)> = Vec::new();
        let mut at = part.start;
        let until = |at: &mut usize, end: u8| {
            let rest = self.bytes.get(*at..part.end)?;
            let length = rest.iter().position(|byte| *byte == end)?;
            *at += length + 1;
            Some(&rest[..length])
        };
        let number = |text: &[u8]| std::str::from_utf8(text).ok()?.parse::<i64>().ok();
        while at < part.end {
            let name = until(&mut at, 0)?;
            let files = number(until(&mut at, b' ')?)?;
            let folders = usize::try_from(number(until(&mut at, b'\n')?)?).ok()?;
            let path = match open.last_mut() {
                Some((above, left)) => {
                    *left = left.checked_sub(1)?;
                    if above.is_empty() { name.to_vec() } else { [above, name].join(&b'/') }
                }
                None => Vec::new(),
            };
            // A negative number says that something inside was changed.
            if files >= 0 {
                self.folders.insert(path.clone(), at as u32);
                at += self.id_size;
            }
            open.push((path, folders));
            while open.last().is_some_and(|(_, left)| *left == 0) {
                open.pop();
            }
            if open.is_empty() {
                break;
            }
        }
        (at <= part.end).then_some(())
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn name(&self, entry: &Entry) -> &[u8] {
        &self.names[entry.name.0 as usize..][..entry.name.1 as usize]
    }

    /// What its contents are called in the store.
    pub fn id(&self, entry: &Entry) -> &[u8] {
        &self.bytes[entry.id as usize..][..self.id_size]
    }

    /// The entries whose names start with `prefix`, among those in `within`.
    pub fn below(&self, within: Range<usize>, prefix: &[u8]) -> Range<usize> {
        let entries = &self.entries[within.clone()];
        let from = entries.partition_point(|entry| self.name(entry) < prefix);
        let count = entries[from..].partition_point(|entry| self.name(entry).starts_with(prefix));
        within.start + from..within.start + from + count
    }

    pub fn has_conflict(&self, within: &Range<usize>) -> bool {
        let first = self.conflicts.partition_point(|at| (*at as usize) < within.start);
        self.conflicts.get(first).is_some_and(|at| (*at as usize) < within.end)
    }

    /// The name in the store of a folder in which nothing changed since. `path` is empty or without a last `/`.
    pub fn folder(&self, path: &[u8]) -> Option<&[u8]> {
        let at = *self.folders.get(path)? as usize;
        self.bytes.get(at..at + self.id_size)
    }

    /// The file changed at the same moment as the list or later, so its size and time prove nothing.
    pub fn may_be_newer(&self, entry: &Entry) -> bool {
        (entry.seconds, entry.nanos) >= self.written
    }

    fn number(&self, at: usize) -> Result<u32, Problem> {
        let bytes = self.bytes.get(at..at + 4).and_then(|bytes| bytes.try_into().ok());
        bytes.map(u32::from_be_bytes).ok_or(DAMAGED)
    }
}

/// Seconds and the rest, as Git stores them.
pub fn split_time(time: SystemTime) -> (u32, u32) {
    let since = time.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    (since.as_secs() as u32, since.subsec_nanos())
}

/// A number with seven bits in each byte, the highest first.
fn back(bytes: &[u8], at: &mut usize) -> Option<usize> {
    let mut next = || {
        *at += 1;
        bytes.get(*at - 1).copied()
    };
    let mut byte = next()?;
    let mut value = usize::from(byte & 0x7F);
    while byte & 0x80 != 0 {
        byte = next()?;
        value = (value + 1).checked_mul(128)? | usize::from(byte & 0x7F);
    }
    Some(value)
}

/// The lists that were read last, because a list of 500,000 files takes a moment.
#[derive(Default)]
pub struct Kept(Mutex<Vec<(PathBuf, Stamp, Arc<Index>)>>);

type Stamp = Option<(SystemTime, u64)>;

impl Kept {
    /// The list as it is on the disk now.
    pub fn get(&self, repository: &Repository) -> Result<Arc<Index>, Problem> {
        let stamp = || {
            let data = fs::metadata(repository.own.join("index")).ok()?;
            Some((data.modified().ok()?, data.len()))
        };
        // Held while reading, so that two questions at the same time do not read the same list twice.
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let now = stamp();
        if let Some(at) = kept.iter().position(|(own, seen, _)| *own == repository.own && *seen == now) {
            let found = kept.remove(at);
            let index = found.2.clone();
            kept.push(found);
            return Ok(index);
        }
        let index = Arc::new(Index::read(repository)?);
        kept.retain(|(own, ..)| *own != repository.own);
        if kept.len() == KEPT {
            kept.remove(0);
        }
        // Git may have written a new one meanwhile. The next question then reads again.
        if stamp() == now {
            kept.push((repository.own.clone(), now, index.clone()));
        }
        Ok(index)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/store/index.rs"]
mod tests;
