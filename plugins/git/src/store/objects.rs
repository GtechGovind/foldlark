//! Reads commits and folders out of Git's store.

use std::{
    cell::OnceCell,
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use backend_system::security::hash::{Kind, hex};
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;

use super::{
    DAMAGED, Problem, Repository,
    pack::{Found, Pack, apply},
    place::{beside, read_small},
};

/// No list of files and no commit is larger. File contents are never read from the store.
pub const LARGEST: usize = 64 << 20;
/// Git itself never makes a longer chain.
const LONGEST_CHAIN: usize = 4096;
/// The changes of one chain together.
const MOST_CHANGES: usize = 256 << 20;

/// The name of a commit, a folder or the contents of a file.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Id(Box<[u8]>);

impl Id {
    pub fn new(bytes: &[u8]) -> Self {
        Self(bytes.into())
    }

    /// Reads it as it is written in text files.
    pub fn parse(text: &str, kind: Kind) -> Option<Self> {
        if text.len() != kind.size() * 2 || !text.is_ascii() {
            return None;
        }
        let byte = |at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok();
        (0..text.len()).step_by(2).map(byte).collect::<Option<Vec<u8>>>().map(|bytes| Self(bytes.into()))
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// The first letters, as Git shows them.
    pub fn short(&self) -> String {
        hex(&self.0[..4]).chars().take(7).collect()
    }
}

/// One line of a folder in a commit.
#[derive(Debug)]
pub struct TreeEntry<'a> {
    pub name: &'a [u8],
    pub is_folder: bool,
    pub mode: u32,
    pub id: &'a [u8],
}

/// Its kind and its contents.
type Object = (Vec<u8>, Vec<u8>);

/// Everything Git has stored for one repository.
pub struct Objects {
    folders: Vec<PathBuf>,
    packs: OnceCell<Vec<Pack>>,
    hash: Kind,
}

impl Objects {
    pub fn new(repository: &Repository) -> Self {
        let own = repository.shared.join("objects");
        let mut folders = vec![own.clone()];
        // A copy made on the same drive may use the store of the first one.
        if let Ok(others) = read_small(&own.join(r"info\alternates")) {
            let others = others.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
            folders.extend(others.filter_map(|other| beside(&own, other, &repository.root)));
        }
        Self { folders, packs: OnceCell::new(), hash: repository.hash }
    }

    pub fn hash(&self) -> Kind {
        self.hash
    }

    /// The contents of an object, which must be of this kind.
    pub fn read(&self, id: &Id, kind: &[u8]) -> Result<Vec<u8>, Problem> {
        let (own, bytes) = self.find(id)?;
        if own == kind { Ok(bytes) } else { Err(DAMAGED) }
    }

    fn find(&self, id: &Id) -> Result<Object, Problem> {
        let mut wanted = id.clone();
        // Changes to make to the object they start from, the last one first.
        let mut changes: Vec<Vec<u8>> = Vec::new();
        let mut followed = HashSet::new();
        let (kind, mut bytes) = 'search: loop {
            // Two that start from each other never end.
            if !followed.insert(wanted.clone()) {
                return Err(DAMAGED);
            }
            if let Some(whole) = self.loose(&wanted)? {
                break whole;
            }
            let packs =
                self.packs.get_or_init(|| self.folders.iter().flat_map(|folder| packs_in(folder, self.hash)).collect());
            let found = packs.iter().find_map(|pack| pack.position(wanted.bytes()).map(|at| (pack, at)));
            let (pack, mut at) = found.ok_or("missing_object")?;
            loop {
                if changes.len() > LONGEST_CHAIN || changes.iter().map(Vec::len).sum::<usize>() > MOST_CHANGES {
                    return Err(DAMAGED);
                }
                match pack.read(at)? {
                    Found::Whole(kind, bytes) => break 'search (kind.to_vec(), bytes),
                    Found::ChangeOfPosition(from, change) => {
                        changes.push(change);
                        at = from;
                    }
                    Found::ChangeOf(from, change) => {
                        changes.push(change);
                        wanted = Id::new(&from);
                        continue 'search;
                    }
                }
            }
        };
        for change in changes.iter().rev() {
            bytes = apply(&bytes, change)?;
        }
        Ok((kind, bytes))
    }

    /// An object in a file of its own.
    fn loose(&self, id: &Id) -> Result<Option<Object>, Problem> {
        let name = hex(id.bytes());
        let place = Path::new(&name[..2]).join(&name[2..]);
        let Some(packed) = self.folders.iter().find_map(|folder| fs::read(folder.join(&place)).ok()) else {
            return Ok(None);
        };
        let whole = decompress_to_vec_zlib_with_limit(&packed, LARGEST).map_err(|_| DAMAGED)?;
        let end = whole.iter().position(|byte| *byte == 0).ok_or(DAMAGED)?;
        let kind = whole[..end].split(|byte| *byte == b' ').next().unwrap_or_default().to_vec();
        Ok(Some((kind, whole[end + 1..].to_vec())))
    }
}

fn packs_in(folder: &Path, hash: Kind) -> Vec<Pack> {
    let Ok(files) = fs::read_dir(folder.join("pack")) else { return Vec::new() };
    let lists = files.flatten().map(|file| file.path()).filter(|path| path.extension().is_some_and(|end| end == "idx"));
    // One that cannot be read may not be needed. An object that is missing then says so.
    lists.filter_map(|list| Pack::open(&list, hash).ok()).collect()
}

/// The lines of a folder in a commit.
pub fn tree_entries(tree: &[u8], hash: Kind) -> impl Iterator<Item = TreeEntry<'_>> {
    let mut rest = tree;
    std::iter::from_fn(move || {
        let space = rest.iter().position(|byte| *byte == b' ')?;
        let end = space + 1 + rest[space + 1..].iter().position(|byte| *byte == 0)?;
        let mode = u32::from_str_radix(std::str::from_utf8(&rest[..space]).ok()?, 8).ok()?;
        let entry = TreeEntry {
            name: &rest[space + 1..end],
            is_folder: mode == 0o40_000,
            mode,
            id: rest.get(end + 1..end + 1 + hash.size())?,
        };
        rest = &rest[end + 1 + hash.size()..];
        Some(entry)
    })
}

#[cfg(test)]
#[path = "../../tests/unit/store/objects.rs"]
mod tests;
