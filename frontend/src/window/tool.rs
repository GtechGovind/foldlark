//! The page of `tools` that lies over the open folder of one tab.

use backend_core::navigation::{Place, Side, TabId};
use gpui::{AppContext, Context, Entity, Window};

use super::{MainWindow, pane::Pane};
use crate::{tools::BatchRename, transfers::Ended};

/// At most one in a window. It goes when its folder is no longer the open one.
pub(super) struct Tool {
    pane: (TabId, Side),
    place: Place,
    page: Entity<BatchRename>,
}

impl MainWindow {
    /// The page that covers the open folder now.
    pub(super) fn tool(&self) -> Option<&Entity<BatchRename>> {
        let tool = self.tool.as_ref()?;
        (self.active_key()?.0 == tool.pane.0 && self.place_of(tool.pane) == Some(&tool.place)).then_some(&tool.page)
    }

    /// Forgets a page whose tab is closed or shows another place.
    pub(super) fn drop_old_tool(&mut self) {
        if self.tool.as_ref().is_some_and(|tool| self.place_of(tool.pane) != Some(&tool.place)) {
            self.tool = None;
        }
    }

    /// Opens the page that renames everything that is selected.
    pub(super) fn show_batch_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((pane, place)) = self.current() else { return };
        let Some(folder) = self.active_pane().and_then(Pane::shown_folder) else { return };
        let items = folder.read(cx).to_rename();
        let page = cx.new(|cx| BatchRename::new(items, self.run.clone(), window, cx));
        self.tool = Some(Tool { pane, place, page });
        self.focus_pane(window, cx);
        cx.notify();
    }

    pub(super) fn close_tool(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tool = None;
        self.focus_pane(window, cx);
        cx.notify();
    }

    /// A batch rename is over. Its page stays when the names clash now.
    pub(super) fn renamed_many(&mut self, ended: &Ended, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tool) = &self.tool else { return };
        if !tool.page.update(cx, |page, cx| page.ended(ended.problem, cx)) {
            return;
        }
        if self.tool().is_some() {
            self.close_tool(window, cx);
        } else {
            self.tool = None;
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/tool.rs"]
mod tests;
