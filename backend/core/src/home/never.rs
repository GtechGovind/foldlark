//! The user's "never suggest" rules.

use std::{collections::HashSet, path::Path};

use crate::items::{ItemKind, ItemPath};

/// One thing the user never wants to see suggested.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Never {
    /// Only this file or folder.
    Item(ItemPath),
    /// This folder and everything below it.
    Folder(ItemPath),
    /// An app, by its id.
    App(String),
    /// A file ending, such as "pdf", with or without the dot.
    FileType(String),
}

/// The list of rules, as the user made them. Capital letters make no difference.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NeverSuggest(Vec<Never>);

impl NeverSuggest {
    /// Adds a rule. Adding the same rule again changes nothing.
    pub fn add(&mut self, rule: Never) {
        if !self.0.iter().any(|old| old.is_same(&rule)) {
            self.0.push(rule);
        }
    }

    /// Takes a rule away, so its items can be suggested again.
    pub fn remove(&mut self, rule: &Never) {
        self.0.retain(|old| !old.is_same(rule));
    }

    /// All rules, oldest first.
    pub fn rules(&self) -> &[Never] {
        &self.0
    }
}

impl Never {
    fn is_same(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other) && self.key() == other.key()
    }

    fn key(&self) -> String {
        match self {
            Self::Item(path) | Self::Folder(path) => path_key(path),
            Self::App(id) => id.to_lowercase(),
            Self::FileType(ending) => ending.trim_start_matches('.').to_lowercase(),
        }
    }
}

/// The rules in a form that is quick to check for thousands of uses.
#[derive(Default)]
pub(super) struct Blocked {
    items: HashSet<String>,
    /// A list, because people have few of these and each is a quick look at the start of a path.
    folders: Vec<String>,
    apps: HashSet<String>,
    file_types: HashSet<String>,
}

impl Blocked {
    pub(super) fn new(rules: &NeverSuggest) -> Self {
        let mut blocked = Self::default();
        for rule in rules.rules() {
            let key = rule.key();
            match rule {
                Never::Folder(_) => blocked.folders.push(key),
                Never::Item(_) => _ = blocked.items.insert(key),
                Never::App(_) => _ = blocked.apps.insert(key),
                Never::FileType(_) => _ = blocked.file_types.insert(key),
            }
        }
        blocked
    }

    /// `key` comes from [`path_key`]. Names that start with a dot belong to programs: nobody works on them,
    /// and the picture on Home could show a secret.
    pub(super) fn has_item(&self, key: &str, kind: ItemKind) -> bool {
        key.contains(r"\.")
            || self.items.contains(key)
            || self.folders.iter().any(|folder| key == folder || is_below(key, folder))
            || (kind == ItemKind::File && !self.file_types.is_empty() && self.file_types.contains(ending(key)))
    }

    /// `key` is the app's id in small letters.
    pub(super) fn has_app(&self, key: &str) -> bool {
        self.apps.contains(key)
    }
}

/// A path in the one form we compare, because Windows sees `C:\A\` and `c:/a` as the same place.
pub(super) fn path_key(path: &Path) -> String {
    let text = path.to_string_lossy();
    // Nearly every path is plain ASCII, which is several times quicker to change.
    let mut key = if text.is_ascii() { text.to_ascii_lowercase() } else { text.to_lowercase() };
    if key.contains('/') {
        key = key.replace('/', "\\");
    }
    // The long-path form of the same place.
    if let Some(rest) = key.strip_prefix(r"\\?\unc\") {
        key = format!(r"\\{rest}");
    } else if let Some(rest) = key.strip_prefix(r"\\?\") {
        key = rest.to_owned();
    }
    key.truncate(key.trim_end_matches('\\').len());
    key
}

/// Whether `key` is anywhere inside `folder`. Both come from [`path_key`].
/// Nothing is inside an empty path, or it would hold every network folder.
pub(super) fn is_below(key: &str, folder: &str) -> bool {
    !folder.is_empty() && key.strip_prefix(folder).is_some_and(|rest| rest.starts_with('\\'))
}

/// The part after the last dot, or nothing for names such as `makefile` and `.gitignore`.
fn ending(key: &str) -> &str {
    let name = key.rsplit('\\').next().unwrap_or(key);
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[dot + 1..],
        _ => "",
    }
}
