//! Selects what a paste or a drop brought, unless the user has gone on meanwhile.

use backend_core::{
    items::ItemPath,
    navigation::{Place, Side, TabId},
};
use gpui::Context;

use super::{MainWindow, pane::Pane};
use crate::app::FileWork;

/// Where the user was when the work began.
pub(super) struct Pasted {
    to: ItemPath,
    pane: (TabId, Side),
    selected: Vec<ItemPath>,
}

impl MainWindow {
    /// Remembers this work when it brings something into the open folder.
    pub(super) fn remember_paste(&mut self, work: &FileWork, cx: &Context<Self>) {
        let (FileWork::Copy { to, .. } | FileWork::Move { to, .. } | FileWork::Link { to, .. }) = work else { return };
        if let Some((pane, Place::Folder(folder))) = self.current()
            && folder == *to
        {
            self.pasted = Some(Pasted { to: folder, pane, selected: self.selected(cx) });
        }
    }

    /// `placed` are the new items in the folder `to`.
    pub(super) fn select_pasted(&mut self, to: &ItemPath, placed: &[ItemPath], cx: &mut Context<Self>) {
        let Some(pasted) = self.pasted.take_if(|pasted| pasted.to == *to) else { return };
        let is_here = self.current() == Some((pasted.pane, Place::Folder(pasted.to)));
        if !is_here || placed.is_empty() || self.selected(cx) != pasted.selected {
            return;
        }
        let names = placed.iter().filter_map(|item| Some(item.file_name()?.to_string_lossy().into_owned())).collect();
        if let Some(folder) = self.active_pane().and_then(Pane::shown_folder).cloned() {
            folder.update(cx, |folder, cx| folder.select_names(names, cx));
        }
    }
}
