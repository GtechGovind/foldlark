//! Leaves out of a search what Git ignores.

use std::{collections::HashMap, path::PathBuf};

use backend_index::{Found, Results};

use crate::{Cancel, git::Git};

/// Asked again with this many times as many results when too few are left.
const MORE: usize = 4;
/// Nobody waits for more than this to be looked at.
const MOST: usize = 12_800;

/// Belongs to one search.
pub struct Unignored<'a> {
    /// `None` when nothing is left out.
    git: Option<Git>,
    /// What was asked before in this search.
    known: HashMap<PathBuf, bool>,
    cancel: &'a Cancel,
}

impl<'a> Unignored<'a> {
    pub fn new(git: Option<Git>, cancel: &'a Cancel) -> Self {
        Self { git, known: HashMap::new(), cancel }
    }

    /// The best `limit` results of `search`, which gets how many it should find.
    pub fn best(&mut self, limit: usize, search: impl Fn(usize) -> Option<Results>) -> Option<Results> {
        if self.git.is_none() {
            return search(limit);
        }
        let mut asked = limit * MORE;
        loop {
            let results = search(asked)?;
            let all = results.found.len();
            let mut found = self.only(results.found);
            let total = results.total - (all - found.len());
            if found.len() >= limit || all < asked || asked >= MOST || self.cancel.is_stopped() {
                found.truncate(limit);
                return Some(Results { found, total });
            }
            asked *= MORE;
        }
    }

    pub fn only(&mut self, mut found: Vec<Found>) -> Vec<Found> {
        let Some(git) = &self.git else { return found };
        let new = found.iter().filter(|found| !self.known.contains_key(&found.path));
        let new: Vec<_> = new.map(|found| found.path.clone()).collect();
        let ignored = git.ignored(new.clone(), self.cancel);
        self.known.extend(new.into_iter().map(|path| {
            let is_ignored = ignored.contains(&path);
            (path, is_ignored)
        }));
        found.retain(|found| self.known.get(&found.path) != Some(&true));
        found
    }
}
