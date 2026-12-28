//! Whether to select what work with files brought. Not when the user has gone on meanwhile.

use backend_core::{
    items::ItemPath,
    navigation::{Place, Side, TabId},
};
use gpui::{Context, Window};

use super::{MainWindow, pane::Pane};
use crate::{app::FileWork, menus};

/// Where the user was when the work began.
pub(super) struct Pasted {
    to: ItemPath,
    pane: (TabId, Side),
    selected: Vec<ItemPath>,
}

/// The same for work that makes or changes something.
pub(super) struct Began {
    /// The number of the work.
    id: usize,
    pane: (TabId, Side),
    /// How often the user had selected something. The names and dates of what is selected may change by themselves.
    choices: usize,
}

impl MainWindow {
    pub(super) fn remember_work(&mut self, id: usize, cx: &Context<Self>) {
        if let (Some((pane, _)), Some(folder)) = (self.current(), self.active_pane().and_then(Pane::shown_folder)) {
            self.began.push(Began { id, pane, choices: folder.read(cx).facts().choices });
        }
    }

    /// Whether the result of this work may be selected. Otherwise the next key would hit something else than what the
    /// user has chosen. Call it once.
    pub(super) fn may_select(&mut self, id: usize, window: &Window, cx: &Context<Self>) -> bool {
        let began = self.began.iter().position(|began| began.id == id).map(|at| self.began.swap_remove(at));
        let Some(folder) = self.active_pane().and_then(Pane::shown_folder) else { return false };
        let facts = folder.read(cx).facts();
        // What was renamed or taken away is not selected any more.
        let is_untouched = facts.selected == 0 || began.as_ref().is_some_and(|it| it.choices == facts.choices);
        let is_here = began.is_none_or(|began| self.current().is_some_and(|(pane, _)| pane == began.pane));
        // An open menu is about what is selected.
        is_here && is_untouched && !menus::is_open(window, cx)
    }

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
