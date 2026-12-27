//! What the window asks about the folder that is shown.

use backend_core::items::{Item, ItemPath, SortOrder};

use backend_engine::operations::ToRename;

use super::{FolderView, draw::states::State};

impl FolderView {
    /// Full paths of the selected items, in the order shown.
    pub fn selected(&self) -> Vec<ItemPath> {
        self.selection.selected(&self.rows.visible).filter_map(|item| self.path(item)).collect()
    }

    /// The selected items for a batch rename, in the order shown. Numbers follow that order.
    pub fn to_rename(&self) -> Vec<ToRename> {
        let item = |at: usize| {
            let item = &self.rows.items[at];
            Some(ToRename { path: self.path(at)?, kind: item.kind, changed: item.modified })
        };
        self.selection.selected(&self.rows.visible).filter_map(item).collect()
    }

    /// The selected items, or all that are shown when nothing is selected. In the order shown.
    pub fn listed(&self) -> Vec<(ItemPath, Item)> {
        let item = |at: usize| Some((self.path(at)?, self.rows.items[at].clone()));
        match self.selection.count() {
            0 => self.rows.visible.iter().copied().filter_map(item).collect(),
            _ => self.selection.selected(&self.rows.visible).filter_map(item).collect(),
        }
    }

    /// What the buttons above the files show as chosen.
    pub fn view(&self) -> ShownAs {
        ShownAs { icons: self.icons.is_some(), order: self.look.order, is_grouped: self.look.is_grouped }
    }

    /// The one selected item, for the panel beside the files.
    pub fn only_selected(&self) -> Option<(ItemPath, Item)> {
        let mut selected = self.selection.selected(&self.rows.visible);
        let item = selected.next().filter(|_| self.selection.count() == 1)?;
        Some((self.path(item)?, self.rows.items[item].clone()))
    }

    /// Up to `count` files that `fits`, around the one that has the keyboard and with it, in the order shown.
    pub fn around(&self, count: usize, fits: impl Fn(&Item) -> bool) -> Vec<(ItemPath, Item)> {
        // More are not looked at, so that a very large folder does not hold up the window.
        const MOST: usize = 2000;
        let visible = &self.rows.visible;
        let Some(here) = self.selection.focused_row(visible) else { return Vec::new() };
        let fits = |row: &usize| fits(&self.rows.items[visible[*row]]);
        let mut before: Vec<_> = (0..here).rev().take(MOST).filter(fits).take(count).collect();
        let mut rows: Vec<_> = (here..visible.len()).take(MOST).filter(fits).take(count).collect();
        // The one in the middle, unless one of the ends is near.
        before.truncate((count / 2).max(count.saturating_sub(rows.len())));
        rows.splice(0..0, before.into_iter().rev());
        rows.truncate(count);
        let of = |row: usize| Some((self.path(visible[row])?, self.rows.items[visible[row]].clone()));
        rows.into_iter().filter_map(of).collect()
    }

    /// What the head of the sheet and the menus need to know.
    pub fn facts(&self) -> FolderFacts {
        FolderFacts {
            shown: self.rows.visible.len(),
            filtered_out: self.rows.filtered_out,
            selected: self.selection.count(),
            selected_size: self.selected_size,
            is_filtered: self.rows.filtered_out > 0,
            is_loading: matches!(self.state, State::Loading { .. }),
            waited: match self.state {
                State::Loading { waited } => waited.filter(|&waited| waited > 0),
                _ => None,
            },
            bin_size: self.bin_size,
        }
    }
}

/// How the folder is drawn.
#[derive(Clone, Copy, Debug)]
pub struct ShownAs {
    pub icons: bool,
    pub order: SortOrder,
    pub is_grouped: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FolderFacts {
    pub shown: usize,
    pub filtered_out: usize,
    pub selected: usize,
    /// Bytes of the selected files. Folders are not counted.
    pub selected_size: u64,
    /// The active filter hides something.
    pub is_filtered: bool,
    pub is_loading: bool,
    /// Whole seconds of waiting, from the first on. `None` when the folder is here.
    pub waited: Option<u64>,
    /// Bytes of everything in the Recycle Bin. Zero in a folder.
    pub bin_size: u64,
}
