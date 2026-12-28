//! Tabs that were closed, and how the last one comes back.

use backend_core::navigation::{ClosedTab, SavedSession, SavedWindow, Tab};
use gpui::{App, Context, Window};

use super::{Kept, changed, own_session};
use crate::window::MainWindow;

/// Makes closed tabs of these windows, newer than all others.
pub(super) fn add_closed(windows: Vec<SavedWindow>, kept: &mut SavedSession) {
    let mut closed = own_session(windows);
    closed.close_all();
    for ClosedTab { tab, at } in closed.closed {
        kept.add_closed(tab, at);
    }
}

/// The tabs of a window that shows something else now.
pub(in crate::window) fn add_closed_tabs(window: SavedWindow, cx: &mut App) {
    add_closed(vec![window], &mut cx.default_global::<Kept>().session);
}

impl MainWindow {
    /// Keeps a tab that is about to close.
    pub(in crate::window) fn keep_closed(&self, tab: &Tab, cx: &mut App) {
        let at = self.tabs.all().iter().position(|other| other.id() == tab.id()).unwrap_or_default();
        let saved = self.saved_tab(tab, cx);
        cx.default_global::<Kept>().session.add_closed(saved, at);
        changed(cx);
    }

    /// Opens the tab that was closed last, where it was.
    pub(in crate::window) fn reopen_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ClosedTab { tab, at }) = cx.default_global::<Kept>().session.closed.pop() else { return };
        let Some(tab) = Tab::restore(tab) else { return };
        self.unchecked.insert(tab.id());
        self.tabs.insert(tab, at);
        self.show_tab(window, cx);
    }
}
