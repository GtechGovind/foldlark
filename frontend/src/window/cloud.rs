//! Keeps files of cloud services on this PC, or only online.

use backend_engine::cloud::{Keep, Kept};
use gpui::{Context, Window};

use super::MainWindow;
use crate::app::Backend;

impl MainWindow {
    pub(super) fn keep_selected(&mut self, how: Keep, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.active_pane().and_then(|pane| pane.shown_folder().cloned()) else { return };
        let Ok(running) = Backend::engine(cx).cloud.keep(self.selected(cx), how) else {
            return self.tell("window.busy", window, cx);
        };
        // It goes on when this page changes.
        cx.spawn_in(window, async move |this, cx| {
            let Some(kept) = running.next().await else { return };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                folder.update(cx, |folder, cx| folder.look_at_clouds(cx));
                this.tell(said(kept, how), window, cx);
            });
        })
        .detach();
    }
}

fn said(kept: Kept, how: Keep) -> &'static str {
    match (kept, how) {
        (Kept { done: 0, .. }, _) => "window.cloud.failed",
        (Kept { failed: 0, .. }, Keep::OnThisPc) => "window.cloud.keeping",
        (Kept { failed: 0, .. }, Keep::Online) => "window.cloud.freeing",
        _ => "window.cloud.some_failed",
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/cloud.rs"]
mod tests;
