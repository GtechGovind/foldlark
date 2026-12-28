//! Network drives: giving a folder a letter, and taking it away.

use backend_core::{
    items::{ItemKind, ItemPath},
    navigation::Place,
};
use backend_engine::{
    drives::DriveKind,
    network::{Connecting, Disconnecting},
};
use gpui::{Context, SharedString, Window};

use super::{MainWindow, words::folder_name};
use crate::{
    app::{Backend, Command},
    ui::text::{t, t_with},
};

/// All messages about a drive that goes share this, so the last one is the only one on screen.
const MESSAGE: &str = "window.disconnect.done";

impl MainWindow {
    /// The window of Windows asks for the folder and the letter. The new drive shows up by itself.
    pub(super) fn map_drive(&mut self, folder: Option<ItemPath>, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(asked) = Backend::engine(cx).network.map_drive(folder) else {
            return self.tell("window.busy", window, cx);
        };
        cx.spawn_in(window, async move |this, cx| {
            if let Some(Connecting::Failed(_)) = asked.next().await {
                // The window may be closed by now.
                let _ = this.update_in(cx, |this, window, cx| this.tell("window.map_failed", window, cx));
            }
        })
        .detach();
    }

    pub(super) fn disconnect(&mut self, root: ItemPath, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        let name = folder_name(&root, &self.sidebar.drives);
        let Ok(running) = Backend::engine(cx).disconnect(root.clone(), force) else {
            return self.tell("window.busy", window, cx);
        };
        cx.spawn_in(window, async move |this, cx| {
            while let Some(news) = running.next().await {
                let update = this.update_in(cx, |this, window, cx| match news {
                    Disconnecting::InUse => {
                        let text = t_with("window.disconnect.in_use", &name);
                        let command = Command::Disconnect { root: root.clone(), force: true };
                        this.offer(text, t("window.disconnect.anyway"), command, window, cx);
                    }
                    news => this.say(MESSAGE, said(news, &name), window, cx),
                });
                if update.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// The one selected folder, when it is on another PC. Whether it is still there is not asked, because a silent PC
    /// would hold up the click. The page says what is wrong.
    pub(super) fn far_folder(&self, cx: &Context<Self>) -> Option<Place> {
        let (path, item) = self.active_pane()?.shown_folder()?.read(cx).only_selected()?;
        let is_far = path.to_string_lossy().starts_with(r"\\")
            || self
                .sidebar
                .drives
                .iter()
                .any(|drive| drive.kind == DriveKind::Network && path.starts_with(&drive.root));
        (is_far && item.kind == ItemKind::Folder).then_some(Place::Folder(path))
    }
}

fn said(news: Disconnecting, name: &str) -> SharedString {
    let key = match news {
        Disconnecting::WaitsForWork => "window.eject.waits",
        Disconnecting::Done => "window.disconnect.done",
        Disconnecting::InUse => "window.disconnect.in_use",
        Disconnecting::Failed(_) => "window.disconnect.failed",
    };
    t_with(key, name).into()
}

#[cfg(test)]
#[path = "../../tests/unit/window/network.rs"]
mod tests;
