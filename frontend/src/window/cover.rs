//! The page of `tools` that lies over the open folder of one tab.

use backend_core::navigation::{Place, Side, TabId};
use backend_engine::operations::Task;
use gpui::{AppContext, Context, Window};

use super::{MainWindow, pane::Pane};
use crate::{
    tools::{BatchRename, CoverPage},
    transfers::Ended,
};

/// At most one in a window. It goes when its folder is no longer the open one.
pub(super) struct OpenCover {
    pane: (TabId, Side),
    place: Place,
    page: CoverPage,
}

impl MainWindow {
    /// The page that covers the open folder now.
    pub(super) fn cover(&self) -> Option<&CoverPage> {
        let cover = self.cover.as_ref()?;
        (self.active_key()?.0 == cover.pane.0 && self.place_of(cover.pane) == Some(&cover.place)).then_some(&cover.page)
    }

    /// Forgets a page whose tab is closed or shows another place.
    pub(super) fn drop_old_cover(&mut self) {
        if self.cover.as_ref().is_some_and(|cover| self.place_of(cover.pane) != Some(&cover.place)) {
            self.cover = None;
        }
        self.renames.retain(|(tab, _)| self.tabs.get(*tab).is_some());
    }

    /// Opens the page that renames everything that is selected, with the steps it had for the same items.
    pub(super) fn show_batch_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.active_pane().and_then(Pane::shown_folder) else { return };
        let (Some((tab, _)), items) = (self.active_key(), folder.read(cx).to_rename()) else { return };
        let kept = self.renames.iter().find(|(of, _)| *of == tab).map(|(_, page)| page.clone());
        let page = kept.filter(|page| page.update(cx, |page, cx| page.open_again(&items, cx))).unwrap_or_else(|| {
            let page = cx.new(|cx| BatchRename::new(items, self.run.clone(), window, cx));
            self.renames.retain(|(of, _)| *of != tab);
            self.renames.push((tab, page.clone()));
            page
        });
        self.show_cover(CoverPage::Rename(page), window, cx);
    }

    /// Lays a page over the open folder.
    pub(super) fn show_cover(&mut self, page: CoverPage, window: &mut Window, cx: &mut Context<Self>) {
        let Some((pane, place)) = self.current() else { return };
        self.cover = Some(OpenCover { pane, place, page });
        self.focus_pane(window, cx);
        cx.notify();
    }

    pub(super) fn close_cover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cover = None;
        self.focus_pane(window, cx);
        cx.notify();
    }

    /// A batch rename is over. Its page stays when the names clash now.
    pub(super) fn renamed_many(&mut self, ended: &Ended, window: &mut Window, cx: &mut Context<Self>) {
        let Task::RenameMany(items) = &ended.task else { return };
        let Some(at) = self.renames.iter().position(|(_, page)| page.read(cx).is_renaming(items)) else { return };
        if !self.renames[at].1.update(cx, |page, cx| page.ended(ended.problem, cx)) {
            return;
        }
        let (_, page) = self.renames.remove(at);
        if !self.cover.as_ref().is_some_and(|cover| matches!(&cover.page, CoverPage::Rename(open) if *open == page)) {
            return;
        }
        if self.cover().is_some() {
            self.close_cover(window, cx);
        } else {
            self.cover = None;
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/cover.rs"]
mod tests;
