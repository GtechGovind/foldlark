//! Keeping a selection while its folder is not on screen.

use super::{Item, Selection};
use std::collections::HashSet;

/// A selection by name, to find it again after the folder was listed anew.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
mod tests {
    use super::super::names::tests::file;
    use super::*;

    #[test]
    fn a_saved_selection_finds_the_same_names() {
        let items = ["a", "b", "c", "odd\u{FFFD}"].map(file);
        let mut selection = Selection::default();
        selection.all(&[0, 1, 2, 3]);
        selection.focus(&[0, 1, 2, 3], 1);
        let saved = selection.save(&items);

        // Listed again: "a" is gone, "c" is hidden and there is a new item.
        let items = ["new", "c", "b", "odd\u{FFFD}"].map(file);
        let visible = [0, 2, 3];
        let restored = Selection::restore(&saved, &items, &visible);
        assert_eq!(restored.selected(&visible).collect::<Vec<_>>(), [2]);
        assert_eq!(restored.count(), 1);
        assert_eq!(restored.focused_row(&visible), Some(1));
    }

    #[test]
    fn a_name_that_is_not_valid_text_never_selects_a_file_that_looks_the_same() {
        let items = ["odd\u{FFFD}", "odd\u{FFFD}"].map(file);
        // Going up saves the folder it came from without looking at the other items.
        let name = "odd\u{FFFD}".to_string();
        let saved = SavedSelection { names: vec![name.clone()], focused: Some(name) };
        let restored = Selection::restore(&saved, &items, &[0, 1]);
        assert_eq!((restored.count(), restored.focused_row(&[0, 1])), (0, None));
    }
}
