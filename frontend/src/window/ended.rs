//! What the window shows when work with files has ended.

use backend_core::{actions::ActionId, items::ItemPath, navigation::Place};
use backend_engine::operations::Task;
use gpui::{AppContext, Context, Entity, Window};

use super::{MainWindow, pane::Pane};
use crate::{
    app::Backend,
    transfers::{Ended, Transfers},
};

impl MainWindow {
    /// Shows the result of file work where the user is looking. It never takes them to another place.
    pub(super) fn work_ended(
        &mut self,
        _: &Entity<Transfers>,
        ended: &Ended,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.read_tree_again(cx);
        if let Task::Copy { to, .. } | Task::Move { to, .. } | Task::Link { to, .. } = &ended.task {
            self.select_pasted(to, &ended.placed, cx);
        }
        let is_free = self.may_select(ended.id, window, cx);
        match &ended.task {
            // From a page that covers the files, so nobody could see it.
            Task::Save { .. } if ended.all_done && self.cover().is_some() => self.tell("tools.saved", window, cx),
            // Ready to type a better name.
            Task::New { .. } | Task::NewFrom { .. } | Task::Save { .. } | Task::Gather { .. } | Task::Admin(_) => {
                if let Some(made) = ended.made.as_ref().filter(|_| is_free) {
                    // Another name would need admin rights again.
                    self.select_here(made, !matches!(ended.task, Task::Admin(_)), cx);
                }
            }
            Task::Extract { .. } | Task::Pack { .. } => {
                if let Some(made) = ended.made.as_ref().filter(|_| is_free) {
                    self.select_here(made, false, cx);
                }
            }
            Task::Fetch { items, reason } if !ended.fetched.is_empty() => {
                self.taken_out(items, *reason, ended.fetched.clone(), window, cx);
            }
            Task::Burn(items) if ended.all_done => self.burn(items.clone(), false, window, cx),
            Task::Rename { item, name } if ended.all_done && is_free => {
                let typed = || item.with_file_name(name);
                self.select_here(&ended.made.clone().unwrap_or_else(typed), false, cx);
            }
            Task::Nest { folder, names } if ended.all_done && is_free => {
                if let Some(first) = names.first() {
                    self.select_here(&folder.with_file_name(first), false, cx);
                }
            }
            Task::Pictures { .. } | Task::Split { .. } | Task::Join(_) => {
                if ended.unchecked {
                    self.tell("tools.split.unchecked", window, cx);
                }
                if let Some(made) = ended.made.as_ref().filter(|_| is_free) {
                    self.select_here(made, false, cx);
                }
            }
            Task::RenameMany(_) => self.renamed_many(ended, window, cx),
            // Pasting files again that were cut and have moved would only fail.
            Task::Move { items, .. } if ended.all_done => {
                if let Ok(clearing) = Backend::engine(cx).shell.clear_cut_files(items.clone()) {
                    cx.background_spawn(async move { while clearing.next().await.is_some() {} }).detach();
                }
            }
            Task::Open(_) if ended.all_done => self.tell("servers.copy_opened", window, cx),
            _ => {}
        }
        if matches!(ended.task, Task::Open(_)) {
            return;
        }
        self.panes.values().for_each(|pane| pane.work_ended(&ended.task, cx));
        if let Task::Move { items, .. } = &ended.task
            && ended.all_done
        {
            self.take_off_shelf(items, window, cx);
        }
        self.check_shelf(cx);
        // Nobody tells when something changes in the Recycle Bin, on a server or on some network drives, and
        // photos follow their folders slowly.
        let silent: Vec<_> = self
            .panes
            .iter()
            .filter_map(|(key, pane)| {
                let folder = pane.shown_folder()?;
                let is_silent = matches!(self.place_of(*key)?, Place::RecycleBin | Place::Photos);
                (is_silent || folder.read(cx).is_not_watched()).then(|| folder.clone())
            })
            .collect();
        for folder in silent {
            folder.update(cx, |folder, cx| folder.action(ActionId::Refresh, window, cx));
        }
    }

    fn select_here(&self, item: &ItemPath, rename: bool, cx: &mut Context<Self>) {
        let shown = self.current().is_some_and(
            |(_, place)| matches!(&place, Place::Folder(folder) if Some(folder.as_path()) == item.parent()),
        );
        if let (true, Some(name), Some(view)) =
            (shown, item.file_name(), self.active_pane().and_then(Pane::shown_folder).cloned())
        {
            view.update(cx, |view, cx| view.select_name(name.to_string_lossy().into_owned(), rename, cx));
        }
    }
}
