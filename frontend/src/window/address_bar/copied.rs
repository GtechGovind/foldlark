//! The path that was copied elsewhere, offered when the box opens.

use backend_core::items::ItemPath;
use backend_engine::Running;
use gpui::Context;

use super::Typing;
use crate::{app::Backend, window::MainWindow};

/// Looks at the clipboard. Tests never use the real one.
fn copied_path(cx: &Context<MainWindow>) -> Option<Running<ItemPath>> {
    if cfg!(test) { None } else { Backend::engine(cx).shell.copied_path().ok() }
}

impl MainWindow {
    /// Offers the path that was copied last, so that Enter goes there.
    pub(super) fn look_for_copied(&mut self, cx: &mut Context<Self>) {
        let Some(look) = copied_path(cx) else { return };
        self.address.offers.copying = Some(cx.spawn(async move |this, cx| {
            let Some(path) = look.next().await else { return };
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| this.offer_copied(path, cx));
        }));
    }

    pub(super) fn offer_copied(&mut self, path: ItemPath, cx: &mut Context<Self>) {
        if self.address.typing == Some(Typing::Path) && self.open_folder().as_ref() != Some(&path) {
            self.address.offers.copied = Some(path);
            self.address.offers.chosen = Some(0);
            cx.notify();
        }
    }
}
