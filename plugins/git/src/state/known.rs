//! What Git knows directly inside one folder.

use std::{collections::HashMap, ops::Range};

use crate::store::Index;

#[derive(Clone, Debug)]
pub enum Kind {
    /// Its first entry. More follow only when versions must be joined.
    File(usize),
    /// Another repository, by its entry.
    Repository(usize),
    /// Everything below it.
    Folder(Range<usize>),
    /// A folder that is not on this disk on purpose, by its entry.
    LeftOut(usize),
}

/// The items of one folder by name.
pub struct Known<'a> {
    items: Vec<(&'a [u8], Kind)>,
    exact: HashMap<&'a [u8], usize>,
    /// Made when a name is not found, because Windows sees no difference between small and capital letters.
    small: std::cell::OnceCell<HashMap<String, usize>>,
}

impl<'a> Known<'a> {
    /// `within` are the entries below the folder, and `skip` is the length of its path with the last `/`.
    pub fn inside(index: &'a Index, within: Range<usize>, skip: usize) -> Self {
        let mut items: Vec<(&[u8], Kind)> = Vec::new();
        let mut at = within.start;
        while at < within.end {
            let entry = &index.entries()[at];
            let path = index.name(entry);
            let rest = &path[skip..];
            if let Some(slash) = rest.iter().position(|byte| *byte == b'/') {
                let below = index.below(at..within.end, &path[..skip + slash + 1]);
                let end = below.end;
                let kind = if entry.is_left_out_folder() { Kind::LeftOut(at) } else { Kind::Folder(below) };
                items.push((&rest[..slash], kind));
                at = end;
                continue;
            }
            let is_new = items.last().is_none_or(|(name, _)| *name != rest);
            if is_new {
                let kind = if entry.is_repository() { Kind::Repository(at) } else { Kind::File(at) };
                items.push((rest, kind));
            }
            at += 1;
        }
        let exact = items.iter().enumerate().map(|(at, (name, _))| (*name, at)).collect();
        Self { items, exact, small: std::cell::OnceCell::new() }
    }

    pub fn find(&self, name: &str) -> Option<&Kind> {
        let at = self.exact.get(name.as_bytes()).or_else(|| {
            let small = |name: &[u8]| String::from_utf8_lossy(name).to_lowercase();
            let all = || self.items.iter().enumerate().map(|(at, (name, _))| (small(name), at)).collect();
            self.small.get_or_init(all).get(&name.to_lowercase())
        });
        at.map(|at| &self.items[*at].1)
    }

    pub fn named(&self) -> impl Iterator<Item = &(&'a [u8], Kind)> {
        self.items.iter()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }
}
