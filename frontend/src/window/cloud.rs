//! Keeps files of cloud services on this PC, or only online, and asks before a large download.

use backend_core::items::ItemPath;
use backend_engine::cloud::{Keep, Kept};
use gpui::{Context, Window};

use super::MainWindow;
use crate::{
    app::{Backend, Command},
    transfers::words::download,
    ui::text::t,
};

impl MainWindow {
    /// Runs `work` for `paths` at once when it downloads little. Otherwise says how much, with a button for `command`.
    pub(super) fn guarded(
        &mut self,
        paths: Vec<ItemPath>,
        command: Command,
        work: impl FnOnce(&mut Self, Vec<ItemPath>, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(asked) = Backend::engine(cx).cloud.guard(paths.clone()) else {
            return self.tell("window.busy", window, cx);
        };
        cx.spawn_in(window, async move |this, cx| {
            let large = asked.next().await;
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| match large {
                Some(large) => this.offer(download(&large), t("transfers.ask.download.yes"), command, window, cx),
                None => work(this, paths, window, cx),
            });
        })
        .detach();
    }

    pub(super) fn keep_selected(&mut self, how: Keep, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.selected(cx);
        if how == Keep::Online {
            return self.keep_now(paths, how, window, cx);
        }
        let command = Command::KeepAndDownload(paths.clone());
        self.guarded(paths, command, move |this, paths, window, cx| this.keep_now(paths, how, window, cx), window, cx);
    }

    pub(super) fn keep_now(&mut self, paths: Vec<ItemPath>, how: Keep, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.active_pane().and_then(|pane| pane.shown_folder().cloned());
        let Ok(running) = Backend::engine(cx).cloud.keep(paths, how) else {
            return self.tell("window.busy", window, cx);
        };
        // It goes on when this page changes.
        cx.spawn_in(window, async move |this, cx| {
            let Some(kept) = running.next().await else { return };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(folder) = folder {
                    folder.update(cx, |folder, cx| folder.look_at_clouds(cx));
                }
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
