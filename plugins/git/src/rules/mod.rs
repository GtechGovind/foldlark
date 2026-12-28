//! Which files Git ignores.

mod pattern;

use std::{
    env,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::store::{Repository, read_small, setting};
use pattern::Pattern;

/// The rules of one folder, and those of the folders around it.
pub struct Rules {
    around: Option<Arc<Rules>>,
    /// How many bytes of a path come before the part that the patterns are about.
    skip: usize,
    patterns: Vec<Pattern>,
}

impl Rules {
    /// The rules for the whole repository: the user's own list, then its unshared one, then `.gitignore`.
    pub fn of(repository: &Repository) -> Arc<Self> {
        let own = users_list().and_then(|path| read_small(&path).ok());
        let unshared = read_small(&repository.shared.join(r"info\exclude")).ok();
        let lists = [own, unshared].into_iter().flatten();
        let patterns = lists.flat_map(|text| parse(&text)).collect();
        let first = Arc::new(Self { around: None, skip: 0, patterns });
        first.inside(&repository.root, b"")
    }

    /// The rules for a folder inside. `path` is its place in the repository, empty for the first one.
    pub fn inside(self: &Arc<Self>, folder: &Path, path: &[u8]) -> Arc<Self> {
        match read_small(&folder.join(".gitignore")) {
            Ok(text) => {
                let skip = if path.is_empty() { 0 } else { path.len() + 1 };
                Arc::new(Self { around: Some(self.clone()), skip, patterns: parse(&text) })
            }
            Err(_) => self.clone(),
        }
    }

    /// Whether the rules ignore this item itself. The folders around it must have been asked before.
    pub fn ignore(&self, path: &[u8], is_folder: bool) -> bool {
        let mut rules = Some(self);
        while let Some(now) = rules {
            let path = path.get(now.skip..).unwrap_or_default();
            // The last rule that fits counts, and closer folders come before farther ones.
            if let Some(pattern) = now.patterns.iter().rev().find(|pattern| pattern.fits(path, is_folder)) {
                return !pattern.is_exception;
            }
            rules = now.around.as_deref();
        }
        false
    }
}

fn parse(text: &str) -> Vec<Pattern> {
    text.trim_start_matches('\u{FEFF}').lines().filter_map(Pattern::new).collect()
}

/// The list that the user keeps for all repositories. A repository cannot name one, because that could be anywhere.
fn users_list() -> Option<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"))?);
    let folder = env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from).join("git");
    let named = [home.join(".gitconfig"), folder.join("config")].iter().find_map(|settings| {
        let path = setting(&read_small(settings).ok()?, "core", "excludesfile")?;
        Some(match path.strip_prefix("~/") {
            Some(inside) => home.join(inside),
            None => home.join(path),
        })
    });
    Some(named.unwrap_or_else(|| folder.join("ignore")))
}

#[cfg(test)]
#[path = "../../tests/unit/rules.rs"]
mod tests;
