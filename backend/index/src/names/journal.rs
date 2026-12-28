//! What was added, renamed and deleted on a drive, for "What changed".
//!
//! Written from what the index saw, never from a guess: what differs after a time without watching
//! is marked, because only the disk before and after is known then.

use std::{
    collections::VecDeque,
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

use crate::{
    drive::list::{HIDDEN, SYSTEM},
    names::{Names, ROOT},
};

/// More is forgotten, the oldest first. About 1 MB.
const MOST: usize = 10_000;
/// The same thing may be reported again a moment later. Older entries are not looked at for that.
const SAME: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Added,
    Renamed,
    Deleted,
}

/// One change, as it was then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub what: What,
    /// Below the top folder. For a new name, the new one.
    pub path: PathBuf,
    /// The path before a rename.
    pub old: Option<PathBuf>,
    pub is_folder: bool,
    /// Seconds since 1970: when it was noticed.
    pub when: u32,
    /// It happened while nobody watched, some time before `when`.
    pub unwatched: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Journal {
    /// Everything from here on is known, in seconds since 1970. Zero before the first look at the drive.
    pub since: u32,
    /// The newest last.
    pub notes: VecDeque<Note>,
}

impl Journal {
    pub fn add(&mut self, note: Note) {
        let last = self.notes.iter().rev().take(SAME).find(|other| other.path == note.path);
        if last.is_some_and(|last| last.what == note.what && last.old == note.old) {
            return;
        }
        if self.notes.len() >= MOST
            && let Some(oldest) = self.notes.pop_front()
        {
            self.since = oldest.when;
        }
        self.notes.push_back(note);
    }

    /// As bytes for the saved copy.
    pub fn write(&self, out: &mut Vec<u8>) {
        let mut number = |number: u32| out.extend(number.to_le_bytes());
        number(self.since);
        number(self.notes.len() as u32);
        for note in &self.notes {
            let what = match note.what {
                What::Added => 0,
                What::Renamed => 1,
                What::Deleted => 2,
            };
            let mut number = |number: u32| out.extend(number.to_le_bytes());
            number(note.when);
            number(what | u32::from(note.is_folder) << 8 | u32::from(note.unwatched) << 9);
            for path in [Some(&note.path), note.old.as_ref()] {
                let units: Vec<u16> = path.map(|path| path.as_os_str().encode_wide().collect()).unwrap_or_default();
                out.extend((units.len() as u32).to_le_bytes());
                out.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
            }
        }
    }

    /// Reads what [`Self::write`] wrote and moves `rest` behind it.
    pub fn read(rest: &mut &[u8]) -> Option<Self> {
        let mut journal = Self { since: number(rest)?, notes: VecDeque::new() };
        for _ in 0..number(rest)? {
            let (when, bits) = (number(rest)?, number(rest)?);
            let what = match bits & 0xFF {
                0 => What::Added,
                1 => What::Renamed,
                2 => What::Deleted,
                _ => return None,
            };
            let (path, old) = (text(rest)?, text(rest)?);
            journal.notes.push_back(Note {
                what,
                path: path.into(),
                old: (!old.is_empty()).then(|| old.into()),
                is_folder: bits & 0x100 != 0,
                when,
                unwatched: bits & 0x200 != 0,
            });
        }
        Some(journal)
    }
}

/// Whether changes in `folder` are only the work of programs: below something hidden, or in Windows itself.
pub fn is_quiet(names: &Names, folder: u32, name: &[u8], flags: u8) -> bool {
    let is_quiet = |parent, name: &[u8], flags: u8| {
        flags & (HIDDEN | SYSTEM) != 0 || parent == ROOT && (name == b"windows" || name.starts_with(b"$"))
    };
    if is_quiet(folder, name, flags) {
        return true;
    }
    let mut at = folder;
    while at != ROOT {
        let parent = names.parents[at as usize];
        if is_quiet(parent, names.block.small(at), names.flags[at as usize]) {
            return true;
        }
        at = parent;
    }
    false
}

pub(super) fn number(rest: &mut &[u8]) -> Option<u32> {
    let (first, after) = rest.split_first_chunk()?;
    *rest = after;
    Some(u32::from_le_bytes(*first))
}

/// A name or path with its length in front.
pub(super) fn text(rest: &mut &[u8]) -> Option<OsString> {
    let length = number(rest)?;
    let (text, after) = rest.split_at_checked((length as usize).checked_mul(2)?)?;
    *rest = after;
    let units: Vec<u16> = text.as_chunks().0.iter().map(|two| u16::from_le_bytes(*two)).collect();
    Some(OsString::from_wide(&units))
}

/// A change on one of the drives, with its full path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    pub note: Note,
    pub path: PathBuf,
}

/// The newest `limit` notes from `since` on, the newest first. Also whether there are more.
pub fn newest(names: &Names, root: &Path, since: u32, limit: usize) -> (Vec<Changed>, bool) {
    let mut fits = names.journal.notes.iter().rev().filter(|note| note.when >= since);
    let changed = |note: &Note| Changed { path: root.join(&note.path), note: note.clone() };
    let found = fits.by_ref().take(limit).map(changed).collect();
    (found, fits.next().is_some())
}

#[cfg(test)]
#[path = "../../tests/unit/names/journal.rs"]
mod tests;
