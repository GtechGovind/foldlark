//! The ways to show a folder, and which one a folder opens with.
//!
//! The closest one wins: what the user left in the folder itself, then a rule for the folder or one above it, then a
//! rule for what is inside, and at last the settings for all folders.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{ColumnView, Settings, columns};
use crate::{
    items::{Column, Common, Item, Kind, SortBy, SortOrder},
    operations::paths::parts,
};

/// How the items of a folder are laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewAs {
    /// One item on each line, with its columns.
    #[default]
    Rows,
    /// Many columns of names, which scroll sideways.
    Names,
    Icons,
    /// A small picture with what matters most beside it.
    Tiles,
    /// Names, with the folders above in columns of their own on the left.
    Columns,
}

/// Everything about how one folder is shown. A missing field means its default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    pub view_as: ViewAs,
    /// In pixels.
    pub icon_size: u16,
    pub sort_by: SortBy,
    pub sort_descending: bool,
    pub then: Option<Column>,
    pub folders_first: bool,
    pub group_by: Option<SortBy>,
    /// The groups that show only their title.
    pub folded: Vec<Common>,
    /// The columns beside the names, in their order.
    #[serde(deserialize_with = "columns::read")]
    pub columns: Vec<ColumnView>,
}

/// A view for many folders at once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewRule {
    #[serde(flatten)]
    pub applies: Applies,
    pub view: View,
}

/// The folders a rule is for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Applies {
    /// This folder and all below it. It is text, because the settings file is.
    Path(String),
    /// Folders with mostly this kind of files.
    Content(Kind),
}

/// Where the view of a folder comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ViewSource {
    /// The settings for all folders.
    #[default]
    Usual,
    /// The user left it like this.
    Own,
    Rule(Applies),
}

/// Fewer files than this say nothing about a folder.
const FEWEST: usize = 3;
/// So many files are looked at. They are enough to know what a folder is for.
const MOST: usize = 1000;

impl Settings {
    /// How folders look that nothing else is known about.
    pub fn usual_view(&self) -> View {
        View {
            view_as: self.open_as,
            icon_size: self.icon_size,
            sort_by: self.sort_by,
            sort_descending: self.sort_descending,
            folders_first: self.folders_first,
            group_by: self.group_by,
            then: None,
            folded: Vec::new(),
            columns: self.columns.clone(),
        }
    }

    /// Every folder that nothing else is known about looks like this one from now on.
    pub fn set_usual_view(&mut self, view: &View) {
        self.open_as = view.view_as;
        self.icon_size = view.icon_size;
        (self.sort_by, self.sort_descending) = (view.sort_by, view.sort_descending);
        self.folders_first = view.folders_first;
        self.group_by = view.group_by;
        self.columns.clone_from(&view.columns);
    }

    /// Adds a rule in place of the one for the same folders.
    pub fn set_view_rule(&mut self, rule: ViewRule) {
        self.forget_view_rule(&rule.applies);
        self.view_rules.push(rule);
    }

    pub fn forget_view_rule(&mut self, applies: &Applies) {
        self.view_rules.retain(|rule| !rule.applies.is_same(applies));
    }
}

impl Default for View {
    fn default() -> Self {
        Settings::default().usual_view()
    }
}

impl View {
    pub fn order(&self) -> SortOrder {
        SortOrder {
            by: self.sort_by,
            descending: self.sort_descending,
            then: self.then,
            folders_first: self.folders_first,
        }
    }
}

impl Applies {
    /// Whether both are for the same folders, however their paths are written.
    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Path(one), Self::Path(other)) => parts(Path::new(one)) == parts(Path::new(other)),
            _ => self == other,
        }
    }
}

/// The rule for this folder. A path wins over content, and the longest path over all others, in whatever order
/// the rules are.
pub fn rule_for<'a>(folder: &Path, content: Option<Kind>, rules: &'a [ViewRule]) -> Option<&'a ViewRule> {
    let folder = parts(folder);
    let exact = |rule: &ViewRule| match &rule.applies {
        Applies::Path(path) => {
            let path = parts(Path::new(path));
            // An empty path in a file edited by hand would fit every folder.
            (!path.is_empty() && folder.starts_with(&path)).then_some(path.len())
        }
        Applies::Content(kind) => (content == Some(*kind)).then_some(0),
    };
    rules.iter().filter_map(|rule| Some((exact(rule)?, rule))).max_by_key(|(exact, _)| *exact).map(|(_, rule)| rule)
}

/// What most files of a folder are, such as pictures. `None` for a mixed one.
pub fn main_kind(items: &[Item]) -> Option<Kind> {
    let files = items.iter().filter(|item| !item.hidden).map(Kind::of).filter(|kind| *kind != Kind::Folder);
    let mut found: Vec<(Kind, usize)> = Vec::new();
    let mut all = 0;
    for kind in files.take(MOST) {
        all += 1;
        match found.iter_mut().find(|(other, _)| *other == kind) {
            Some((_, count)) => *count += 1,
            None => found.push((kind, 1)),
        }
    }
    let (kind, count) = found.into_iter().max_by_key(|(_, count)| *count)?;
    (kind != Kind::Other && count >= FEWEST && count * 3 > all * 2).then_some(kind)
}

#[cfg(test)]
#[path = "../../tests/unit/settings/views.rs"]
mod tests;
