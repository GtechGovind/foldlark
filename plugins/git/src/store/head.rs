//! Which commit is checked out.

use super::{DAMAGED, Id, Objects, Problem, Repository, place::read_small};

/// A name may point to another name, but not for ever.
const DEEPEST: usize = 5;

pub struct Checked {
    /// `None` when a single commit is checked out.
    pub branch: Option<String>,
    /// `None` before the first commit.
    pub commit: Option<Id>,
}

/// Reads HEAD and the branch it names.
pub fn checked_out(repository: &Repository) -> Result<Checked, Problem> {
    let mut text = read_small(&repository.own.join("HEAD")).map_err(|_| DAMAGED)?;
    let mut branch = None;
    for _ in 0..DEEPEST {
        let Some(name) = text.trim().strip_prefix("ref:").map(|name| name.trim().to_owned()) else {
            return Ok(Checked { branch, commit: Some(Id::parse(text.trim(), repository.hash).ok_or(DAMAGED)?) });
        };
        if !is_sound(&name) {
            return Err(DAMAGED);
        }
        branch.get_or_insert_with(|| name.strip_prefix("refs/heads/").unwrap_or(&name).to_owned());
        match reference(repository, &name) {
            Some(next) => text = next,
            None => return Ok(Checked { branch, commit: None }),
        }
    }
    Err(DAMAGED)
}

/// What `name` points to, in a file of its own or in the list of all.
fn reference(repository: &Repository, name: &str) -> Option<String> {
    let path = name.replace('/', "\\");
    let own = read_small(&repository.own.join(&path)).or_else(|_| read_small(&repository.shared.join(&path)));
    own.ok().or_else(|| {
        let all = std::fs::read(repository.shared.join("packed-refs")).ok()?;
        let all = String::from_utf8_lossy(&all);
        let mut lines = all.lines().filter_map(|line| line.split_once(' '));
        lines.find(|(_, own)| own.trim() == name).map(|(id, _)| id.to_owned())
    })
}

/// It becomes part of a path, so it must not lead out of Git's folder.
fn is_sound(name: &str) -> bool {
    name.starts_with("refs/")
        && name.split('/').all(|part| !part.is_empty() && !part.starts_with('.') && !part.ends_with('.'))
        && !name.contains([':', '\\', '?', '*', '<', '>', '|', '"'])
        && !name.contains(|letter: char| letter.is_control())
}

/// The folder of a commit.
pub fn tree_of(objects: &Objects, commit: &Id) -> Result<Id, Problem> {
    let commit = objects.read(commit, b"commit")?;
    let line = commit.split(|byte| *byte == b'\n').next().unwrap_or_default();
    let id = line.strip_prefix(b"tree ").and_then(|id| std::str::from_utf8(id).ok()).ok_or(DAMAGED)?;
    Id::parse(id, objects.hash()).ok_or(DAMAGED)
}
