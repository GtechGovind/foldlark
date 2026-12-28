//! The folder tree as a flat list of lines, so that only the visible ones are ever drawn.

use std::path::Path;

use crate::items::ItemPath;

/// One folder in the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    pub path: ItemPath,
    /// How many folders of the tree are above it.
    pub depth: usize,
    pub state: BranchState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BranchState {
    Closed,
    /// Open, and its folders are not known yet.
    Reading,
    Open,
    /// It was read and has no folders in it.
    Empty,
}

/// Which folders are open, and all lines from top to bottom.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree(Vec<Branch>);

impl Tree {
    pub fn branches(&self) -> &[Branch] {
        &self.0
    }

    pub fn place(&self, path: &Path) -> Option<usize> {
        self.0.iter().position(|branch| is_same(&branch.path, path))
    }

    /// Sets the drives. What was open below one that stays is kept.
    pub fn set_roots(&mut self, roots: &[ItemPath]) {
        self.0 = self.merged(0..self.0.len(), 0, roots);
    }

    /// Opens a folder. Its folders must be read next, unless this returns false.
    pub fn open(&mut self, path: &Path) -> bool {
        let branch = self.place(path).map(|at| &mut self.0[at]);
        match branch {
            Some(branch) if matches!(branch.state, BranchState::Closed | BranchState::Empty) => {
                branch.state = BranchState::Reading;
                true
            }
            _ => false,
        }
    }

    pub fn close(&mut self, path: &Path) {
        let Some(at) = self.place(path) else { return };
        let end = self.end_of(at);
        self.0.drain(at + 1..end);
        self.0[at].state = BranchState::Closed;
    }

    /// Puts the folders of an open branch in the tree. What was open below them is kept.
    ///
    /// A branch that was closed meanwhile stays closed.
    pub fn fill(&mut self, path: &Path, folders: &[ItemPath]) {
        let Some(at) = self.place(path).filter(|at| self.0[*at].state != BranchState::Closed) else { return };
        let below = at + 1..self.end_of(at);
        let new = self.merged(below.clone(), self.0[at].depth + 1, folders);
        self.0.splice(below, new);
        self.0[at].state = if folders.is_empty() { BranchState::Empty } else { BranchState::Open };
    }

    /// The next folder to open on the way to `target`, one level at a time. `None` when the way is open, or when
    /// the tree cannot go further, such as below a hidden folder.
    pub fn next_to(&self, target: &Path) -> Option<ItemPath> {
        let above = |branch: &&Branch| !is_same(&branch.path, target) && is_above(&branch.path, target);
        // The deepest one is the last, because a folder always comes after the ones above it.
        let deepest = self.0.iter().rfind(above)?;
        (deepest.state == BranchState::Closed).then(|| deepest.path.clone())
    }

    /// The line that stands for `target`: its own, or the closest one above it.
    pub fn nearest(&self, target: &Path) -> Option<usize> {
        self.0.iter().rposition(|branch| is_above(&branch.path, target))
    }

    /// The line above in the tree, not in the list.
    pub fn parent(&self, at: usize) -> Option<usize> {
        let depth = self.0.get(at)?.depth;
        self.0[..at].iter().rposition(|branch| branch.depth < depth)
    }

    /// Everything that is open, for reading it again.
    pub fn opened(&self) -> Vec<ItemPath> {
        self.0.iter().filter(|branch| branch.state != BranchState::Closed).map(|branch| branch.path.clone()).collect()
    }

    /// Behind the last line below this one.
    fn end_of(&self, at: usize) -> usize {
        let depth = self.0[at].depth;
        self.0[at + 1..].iter().position(|branch| branch.depth <= depth).map_or(self.0.len(), |next| at + 1 + next)
    }

    fn merged(&self, old: std::ops::Range<usize>, depth: usize, folders: &[ItemPath]) -> Vec<Branch> {
        // Few are open, so only those are looked for among the new ones.
        let kept: Vec<usize> =
            old.filter(|at| self.0[*at].depth == depth && self.0[*at].state != BranchState::Closed).collect();
        let mut new = Vec::with_capacity(folders.len());
        for folder in folders {
            match kept.iter().find(|at| is_same(&self.0[**at].path, folder)) {
                Some(at) => new.extend_from_slice(&self.0[*at..self.end_of(*at)]),
                None => new.push(Branch { path: folder.clone(), depth, state: BranchState::Closed }),
            }
        }
        new
    }
}

fn is_same(one: &Path, other: &Path) -> bool {
    one.as_os_str().eq_ignore_ascii_case(other)
}

/// Also true for the folder itself.
fn is_above(folder: &Path, target: &Path) -> bool {
    let mut parts = target.components();
    folder
        .components()
        .all(|part| parts.next().is_some_and(|other| part.as_os_str().eq_ignore_ascii_case(other.as_os_str())))
}

#[cfg(test)]
#[path = "../../tests/unit/navigation/tree.rs"]
mod tests;
