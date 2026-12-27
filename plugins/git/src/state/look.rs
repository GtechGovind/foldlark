//! Looks at files and folders and says what is different.

use std::{
    fs, io,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use plugin_api::git::State;
use rayon::prelude::*;

use super::{Kind, Known, contents::Reader, staged::Committed};
use crate::{
    rules::Rules,
    store::{Entry, Id, Index, Repository, checked_out, split_time},
};

/// Folders inside folders. Deeper ones would need more memory than a thread has, and nobody has them.
const DEEPEST: usize = 200;

/// One item on the disk.
pub struct Listed {
    pub name: String,
    pub is_folder: bool,
    is_link: bool,
    size: u64,
    modified: Option<SystemTime>,
}

/// Reads a folder. Items that vanish meanwhile are left out.
pub fn list(folder: &Path) -> io::Result<Vec<Listed>> {
    let listed = fs::read_dir(folder)?.flatten().filter_map(|entry| {
        // Windows gives these together with the name.
        let data = entry.metadata().ok()?;
        let kind = data.file_type();
        Some(Listed {
            name: entry.file_name().to_string_lossy().into_owned(),
            is_folder: kind.is_dir(),
            is_link: kind.is_symlink(),
            size: data.len(),
            modified: data.modified().ok(),
        })
    });
    // Git's own files belong to nobody's work.
    Ok(listed.filter(|item| !item.name.eq_ignore_ascii_case(".git")).collect())
}

/// A folder inside the repository.
#[derive(Clone)]
pub struct Folder {
    pub on_disk: PathBuf,
    /// Its place in the repository, with `/` between names and none at the end.
    pub path: Vec<u8>,
    /// What Git knows below it.
    pub below: Range<usize>,
    rules: Arc<Rules>,
    /// A rule is about this folder or one around it. Then only what Git knows already is not ignored.
    is_ignored: bool,
    depth: usize,
}

impl Folder {
    pub fn top(repository: &Repository, index: &Index) -> Self {
        let below = 0..index.entries().len();
        Self {
            on_disk: repository.root.clone(),
            path: Vec::new(),
            below,
            rules: Rules::of(repository),
            is_ignored: false,
            depth: 0,
        }
    }

    /// The folder `name` in this one, when Git knows `below` in it.
    pub fn inside(&self, name: &str, below: Range<usize>) -> Self {
        let (on_disk, path) = (self.on_disk.join(name), self.path_of(name));
        let is_ignored = self.is_ignored || self.rules.ignore(&path, true);
        let rules = self.rules.inside(&on_disk, &path);
        Self { on_disk, path, below, rules, is_ignored, depth: self.depth + 1 }
    }

    /// Whether an item is ignored that Git does not know.
    pub fn ignores(&self, name: &str, is_folder: bool) -> bool {
        self.is_ignored || self.rules.ignore(&self.path_of(name), is_folder)
    }

    fn path_of(&self, name: &str) -> Vec<u8> {
        if self.path.is_empty() { name.into() } else { [&self.path, name.as_bytes()].join(&b'/') }
    }

    pub fn known<'a>(&self, index: &'a Index) -> Known<'a> {
        let skip = if self.path.is_empty() { 0 } else { self.path.len() + 1 };
        Known::inside(index, self.below.clone(), skip)
    }
}

/// What the files of a folder that Git does not know are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unknown {
    /// There are none.
    Nothing,
    OnlyIgnored,
    New,
}

pub struct Look<'a> {
    pub index: &'a Index,
    pub stopped: &'a (dyn Fn() -> bool + Sync),
    pub reader: &'a Reader,
}

impl Look<'_> {
    /// How one file differs. `committed` is only asked when the file is as it was chosen.
    pub fn file(&self, inside: &Folder, item: &Listed, at: usize, committed: Option<&Committed>) -> Option<State> {
        let entry = &self.index.entries()[at];
        if entry.stage > 0 {
            return Some(State::Conflict);
        }
        if entry.is_announced {
            return Some(State::New);
        }
        if item.is_folder || self.is_changed(&inside.on_disk.join(&item.name), item, entry) {
            return Some(State::Changed);
        }
        let name = self.index.name(entry).rsplit(|byte| *byte == b'/').next().unwrap_or_default();
        committed.is_some_and(|committed| committed.is_file_staged(name, at)).then_some(State::Staged)
    }

    fn is_changed(&self, path: &Path, item: &Listed, entry: &Entry) -> bool {
        if entry.is_skipped {
            return false;
        }
        let time = item.modified.map(split_time).unwrap_or_default();
        // Some programs leave out the parts of a second.
        let is_same_time = time.0 == entry.seconds && (entry.nanos == 0 || time.1 == entry.nanos);
        if is_same_time && item.size as u32 == entry.size && !self.index.may_be_newer(entry) {
            return false;
        }
        // What cannot be told gets no mark.
        self.reader.is_same(path, item.is_link && entry.is_link(), self.index.id(entry), self.stopped) == Some(false)
    }

    /// How the disk differs from what was chosen, for a folder that Git knows.
    pub fn folder(&self, folder: &Folder) -> Option<State> {
        if self.index.has_conflict(&folder.below) {
            return Some(State::Conflict);
        }
        self.has_changes(folder).then_some(State::Changed)
    }

    /// The same between what was chosen and the last commit. `name` is the folder's own name.
    pub fn folder_staged(&self, folder: &Folder, name: &[u8], committed: Option<&Committed>) -> Option<State> {
        let is_staged = committed?.is_folder_staged(name, &folder.path, folder.below.clone(), self.stopped);
        // A damaged store only means that this cannot be told.
        is_staged.unwrap_or(false).then_some(State::Staged)
    }

    /// How a folder that Git does not know is shown.
    pub fn unknown_folder(&self, folder: &Folder) -> Option<State> {
        match self.unknown(folder) {
            Unknown::Nothing => None,
            Unknown::OnlyIgnored => Some(State::Ignored),
            Unknown::New => Some(State::New),
        }
    }

    /// Whether another repository inside this one is at another commit, or has changes of its own.
    pub fn repository(&self, folder: &Path, at: usize) -> Option<State> {
        let entry = &self.index.entries()[at];
        if entry.stage > 0 {
            return Some(State::Conflict);
        }
        // Without one it was never fetched, which is no change.
        let inner = Repository::around(folder).ok().filter(|inner| inner.root == folder)?;
        let commit = checked_out(&inner).ok()?.commit;
        if commit != Some(Id::new(self.index.id(entry))) {
            return Some(State::Changed);
        }
        let index = Index::read(&inner).ok()?;
        let look = Look { index: &index, stopped: self.stopped, reader: self.reader };
        look.has_changes(&Folder::top(&inner, &index)).then_some(State::Changed)
    }

    /// Stops at the first change, so only a folder without any is read completely.
    fn has_changes(&self, folder: &Folder) -> bool {
        if folder.depth > DEEPEST || (self.stopped)() {
            return false;
        }
        let known = folder.known(self.index);
        let Ok(items) = list(&folder.on_disk) else { return false };
        let mut found = 0;
        let (mut known_folders, mut others) = (Vec::new(), Vec::new());
        for item in &items {
            match known.find(&item.name) {
                Some(kind) => {
                    found += 1;
                    match kind {
                        Kind::File(at) if self.file(folder, item, *at, None).is_some() => return true,
                        Kind::File(_) | Kind::LeftOut(_) => {}
                        Kind::Repository(at) => {
                            if self.repository(&folder.on_disk.join(&item.name), *at).is_some() {
                                return true;
                            }
                        }
                        Kind::Folder(below) if item.is_folder => {
                            known_folders.push(folder.inside(&item.name, below.clone()));
                        }
                        Kind::Folder(_) => return true,
                    }
                }
                None if folder.ignores(&item.name, item.is_folder) => {}
                None if item.is_folder => others.push(folder.inside(&item.name, 0..0)),
                None => return true,
            }
        }
        (found < known.len() && self.has_gone(&known, &items))
            || others.iter().any(|other| self.unknown(other) == Unknown::New)
            || known_folders.par_iter().any(|folder| self.has_changes(folder))
    }

    /// Whether something that should be here is not.
    fn has_gone(&self, known: &Known, items: &[Listed]) -> bool {
        let here: std::collections::HashSet<String> = items.iter().map(|item| item.name.to_lowercase()).collect();
        let is_here = |name: &[u8]| here.contains(&String::from_utf8_lossy(name).to_lowercase());
        known.named().any(|(name, kind)| !is_here(name) && self.is_expected(kind))
    }

    /// Whether Git thinks that this is on the disk.
    pub fn is_expected(&self, kind: &Kind) -> bool {
        let entries = self.index.entries();
        match kind {
            Kind::File(at) => !entries[*at].is_skipped,
            Kind::Folder(below) => entries[below.clone()].iter().any(|entry| !entry.is_skipped),
            Kind::Repository(_) | Kind::LeftOut(_) => false,
        }
    }

    fn unknown(&self, folder: &Folder) -> Unknown {
        if folder.depth > DEEPEST || (self.stopped)() {
            return Unknown::Nothing;
        }
        // Git shows another repository as one new thing and does not look inside.
        if folder.on_disk.join(".git").exists() {
            return Unknown::New;
        }
        let Ok(items) = list(&folder.on_disk) else { return Unknown::Nothing };
        let mut result = Unknown::Nothing;
        let mut folders = Vec::new();
        for item in &items {
            if folder.ignores(&item.name, item.is_folder) {
                result = Unknown::OnlyIgnored;
            } else if item.is_folder {
                folders.push(item);
            } else {
                return Unknown::New;
            }
        }
        for item in folders {
            match self.unknown(&folder.inside(&item.name, 0..0)) {
                Unknown::New => return Unknown::New,
                Unknown::OnlyIgnored => result = Unknown::OnlyIgnored,
                Unknown::Nothing => {}
            }
        }
        result
    }
}
