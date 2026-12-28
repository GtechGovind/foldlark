//! Taking over how File Explorer was set up, without touching what the user chose here.

use super::{Settings, StartIn, ViewAs};
use crate::items::SortBy;

/// What File Explorer is set to. `None` for what it does not say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExplorerChoices {
    pub show_hidden: Option<bool>,
    pub show_protected: Option<bool>,
    pub show_endings: Option<bool>,
    pub thumbnails: Option<bool>,
    pub one_click: Option<bool>,
    /// Rows closer together.
    pub compact: Option<bool>,
    pub starts_in_downloads: Option<bool>,
    /// How most of the folders the user has opened are shown.
    pub as_icons: Option<bool>,
    pub icon_size: Option<u16>,
    pub sort: Option<(SortBy, bool)>,
}

/// The height of a row when File Explorer shows them close together.
const COMPACT_ROW: u16 = 32;

impl Settings {
    /// Uses `theirs` where the user has not chosen anything here. Returns how many settings changed.
    ///
    /// What came over once never comes again, so a second import cannot undo a later choice.
    pub fn take_from_explorer(&mut self, theirs: &ExplorerChoices) -> usize {
        let usual = Self::default();
        let mut taken = 0;
        macro_rules! take {
            ($field:ident, $value:expr) => {
                if let Some(value) = $value {
                    let name = stringify!($field);
                    let is_new = !self.from_explorer.iter().any(|one| one == name);
                    if is_new && self.$field == usual.$field {
                        self.from_explorer.push(name.into());
                        if self.$field != value {
                            self.$field = value;
                            taken += 1;
                        }
                    }
                }
            };
        }
        take!(show_hidden, theirs.show_hidden);
        take!(show_protected, theirs.show_protected);
        take!(show_endings, theirs.show_endings);
        take!(thumbnails, theirs.thumbnails);
        take!(one_click, theirs.one_click);
        take!(row_height, theirs.compact.filter(|is_compact| *is_compact).map(|_| COMPACT_ROW));
        take!(start_in, theirs.starts_in_downloads.filter(|downloads| *downloads).map(|_| StartIn::Downloads));
        take!(open_as, theirs.as_icons.map(|icons| if icons { ViewAs::Icons } else { ViewAs::Rows }));
        take!(icon_size, theirs.icon_size.map(|size| size.clamp(64, 192) / 8 * 8));
        // The two belong together: a new column with the old direction would be neither choice.
        if self.sort_descending == usual.sort_descending {
            let before = self.sort_by;
            take!(sort_by, theirs.sort.map(|(by, _)| by));
            if self.sort_by != before {
                take!(sort_descending, theirs.sort.map(|(_, descending)| descending));
            }
        }
        taken
    }

    /// Whether a pin of File Explorer came over before. If the user took it off here since then, it stays off.
    pub fn is_pin_taken(&self, path: &str) -> bool {
        self.from_explorer.iter().any(|one| one.eq_ignore_ascii_case(path))
    }

    pub fn pin_taken(&mut self, path: &str) {
        if !self.is_pin_taken(path) {
            self.from_explorer.push(path.into());
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/settings/explorer.rs"]
mod tests;
