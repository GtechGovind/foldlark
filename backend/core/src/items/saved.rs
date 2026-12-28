//! Keeping a selection while its folder is not on screen.

use super::{Item, Selection};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// A selection by name, to find it again after the folder was listed anew.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSelection {
    pub names: Vec<String>,
    pub focused: Option<String>,
}

impl Selection {
    /// Remembers the selection by name, for history and for listing the folder again.
    pub fn save(&self, items: &[Item]) -> SavedSelection {
        let selected = items.iter().enumerate().filter(|(position, _)| self.is_selected(*position));
        SavedSelection {
            names: selected.map(|(_, item)| item.name.clone()).collect(),
            focused: self.focused.and_then(|item| items.get(item)).map(|item| item.name.clone()),
        }
    }

    /// Finds a saved selection again. Names that are gone or not visible are left out.
    pub fn restore(saved: &SavedSelection, items: &[Item], visible: &[usize]) -> Self {
        // Two names that are not valid text can look the same here. Better lost than on the wrong file.
        let clear = |name: &&str| !name.contains(char::REPLACEMENT_CHARACTER);
        let names: HashSet<&str> = saved.names.iter().map(String::as_str).filter(clear).collect();
        let focused = saved.focused.as_deref().filter(clear);
        let mut selection = Self::default();
        for &item in visible {
            let name = items[item].name.as_str();
            if names.contains(name) {
                selection.mark(item);
            }
            if focused == Some(name) {
                selection.start_at(item);
            }
        }
        selection
    }
}

#[cfg(test)]
#[path = "../../tests/unit/items/saved.rs"]
mod tests;
