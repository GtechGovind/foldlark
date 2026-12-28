//! What the window asks about the folder that is shown.

use std::path::Path;

use backend_core::{
    items::{Group, Item, ItemKind, ItemPath, Kind, SortBy, SortOrder},
    settings::{ViewAs, ViewSource},
};
use backend_engine::{archives::InArchive, files::Rows, operations::ToRename, sizes::Total};
use gpui::App;

use super::{FolderView, ShownColumn, draw::states::State};

impl FolderView {
    /// Full paths of the selected items, in the order shown.
    pub fn selected(&self) -> Vec<ItemPath> {
        self.selection.selected(&self.rows.visible).filter_map(|item| self.path(item)).collect()
    }

    /// The two selected items, when they are two.
    pub fn two_selected(&self) -> Option<[(ItemPath, ItemKind); 2]> {
        if self.selection.count() != 2 {
            return None;
        }
        let mut selected = self.selection.selected(&self.rows.visible);
        let mut next = || selected.next().and_then(|item| Some((self.path(item)?, self.rows.items[item].kind)));
        Some([next()?, next()?])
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

    /// The archive that the open folder is in, once it was read.
    pub fn archive(&self) -> Option<&InArchive> {
        self.rows.archive.as_ref()
    }

    /// Changes in this folder do not show by themselves.
    pub fn is_not_watched(&self) -> bool {
        self.not_watched && self.folder.is_some()
    }

    /// What the buttons above the files show as chosen.
    pub fn view(&self, cx: &App) -> ShownAs {
        ShownAs {
            columns: self.all_columns(cx),
            view_as: self.view_as,
            is_flat: self.look.is_flat,
            order: self.look.order,
            group: self.look.group,
            source: self.origin.source.clone().unwrap_or_default(),
            content: self.origin.content,
        }
    }

    /// What this folder holds in all, when the index knows it.
    /// Only for items of the open folder itself: names may repeat in the folders inside it.
    pub fn total(&self, position: usize) -> Option<&Total> {
        total(&self.rows, position)
    }

    /// Like [`Self::total`], for the one selected item.
    pub fn total_of_selected(&self) -> Option<&Total> {
        let selected = self.selection.selected(&self.rows.visible).next();
        self.total(selected.filter(|_| self.selection.count() == 1)?)
    }

    /// The drives whose deleted items are in the open Recycle Bin.
    pub fn bin_drives(&self) -> Vec<ItemPath> {
        let mut roots: Vec<&Path> = self.rows.bin.iter().filter_map(|item| item.path.ancestors().last()).collect();
        roots.sort_unstable();
        roots.dedup();
        roots.into_iter().map(Path::to_owned).collect()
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

    /// The titles say already on which day something was changed.
    pub(super) fn has_day_titles(&self) -> bool {
        self.look.group == Some(SortBy::Date) && !self.rows.groups.is_empty()
    }

    /// Items of groups that show only their title.
    fn folded_away(&self) -> usize {
        self.rows.groups.iter().filter(|group| group.is_folded).map(|group: &Group| group.items).sum()
    }

    /// What the head of the sheet and the menus need to know.
    pub fn facts(&self) -> FolderFacts {
        FolderFacts {
            shown: self.rows.visible.len() + self.folded_away(),
            filtered_out: self.rows.filtered_out,
            selected: self.selection.count(),
            selected_size: self.selected_size,
            selected_sign: self.selected_sign,
            choices: self.choices,
            only_archives: self.only_archives,
            two_folders: self.two_folders,
            is_loading: matches!(self.state, State::Loading { .. }),
            is_failed: matches!(self.state, State::Failed { .. }) && !self.rows.is_last_known,
            waited: match self.state {
                State::Loading { waited } => waited.filter(|&waited| waited > 0),
                _ => None,
            },
            bin_size: self.bin_size,
            is_in_cloud: self.is_in_cloud(),
        }
    }
}

/// How the folder is drawn.
#[derive(Clone, Debug)]
pub struct ShownAs {
    pub view_as: ViewAs,
    /// The columns beside the names, also the hidden ones.
    pub columns: Vec<ShownColumn>,
    /// Everything below the folder is shown too.
    pub is_flat: bool,
    pub order: SortOrder,
    /// Divided by this column.
    pub group: Option<SortBy>,
    /// Where this comes from.
    pub source: ViewSource,
    /// What most files are.
    pub content: Option<Kind>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FolderFacts {
    pub shown: usize,
    pub filtered_out: usize,
    pub selected: usize,
    /// Bytes of what is selected, with the folders as far as the index knows them.
    pub selected_size: u64,
    /// Another number for another selection, also when a selected item has changed.
    pub selected_sign: u64,
    /// Grows whenever the user selects something.
    pub choices: usize,
    /// Every selected item is an archive.
    pub only_archives: bool,
    pub two_folders: bool,
    pub is_loading: bool,
    /// It could not be opened, and nothing of it is shown.
    pub is_failed: bool,
    /// Whole seconds of waiting, from the first on. `None` when the folder is here.
    pub waited: Option<u64>,
    /// Bytes of everything in the Recycle Bin. Zero in a folder.
    pub bin_size: u64,
    /// A cloud service keeps this folder in step.
    pub is_in_cloud: bool,
}

pub(super) fn total(rows: &Rows, position: usize) -> Option<&Total> {
    let item = rows.items.get(position).filter(|item| item.kind == ItemKind::Folder)?;
    rows.sizes.get(&item.name).filter(|_| rows.below.folder(position) == Path::new(""))
}
