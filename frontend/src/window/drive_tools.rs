//! Mounts disk images, locks and unlocks drives, and opens the tools of Windows for a drive.

use backend_core::{items::ItemPath, navigation::Place};
use backend_engine::{
    Running,
    bitlocker::Locking,
    drive_tools::{DriveTool, Mounting},
};
use gpui::{Context, Window};

use super::{
    MainWindow,
    going::Step,
    words::{folder_name, not_opened},
};
use crate::{
    app::Backend,
    ui::text::{t, t_with},
};

impl MainWindow {
    /// Shows the inside of an image, also when files like it open with another program.
    pub(super) fn mount(&mut self, image: ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_mount(Backend::engine(cx).drives.mount(image), window, cx);
    }

    pub(super) fn open_image(&mut self, image: ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_mount(Backend::engine(cx).drives.open_image(image), window, cx);
    }

    fn follow_mount(
        &mut self,
        running: std::io::Result<Running<Mounting>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(running) = running else { return self.tell("window.busy", window, cx) };
        let asked_from = self.current();
        cx.spawn_in(window, async move |this, cx| {
            let Some(news) = running.next().await else { return };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| match news {
                // Someone who went on meanwhile must not be pulled away. The drive is in the sidebar.
                Mounting::Done(root) if this.current() == asked_from => {
                    this.go_to(Step::To(Place::Folder(root)), window, cx);
                }
                Mounting::Done(_) | Mounting::Elsewhere => {}
                Mounting::Failed(code) => this.tell(not_mounted(code), window, cx),
            });
        })
        .detach();
    }

    pub(super) fn open_drive_tool(
        &mut self,
        root: ItemPath,
        tool: DriveTool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opened = Backend::engine(cx).drives.open_tool(root, tool);
        self.tell_failures(opened, |_| "window.tool_failed", window, cx);
    }

    pub(super) fn unlock_drive(&mut self, root: ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_lock(Backend::engine(cx).drives.unlock(root.clone()), root, "window.unlock_failed", window, cx);
    }

    pub(super) fn lock_drive(&mut self, root: ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_lock(Backend::engine(cx).lock_drive(root.clone()), root, "window.lock_failed", window, cx);
    }

    fn follow_lock(
        &mut self,
        running: std::io::Result<Running<Locking>>,
        root: ItemPath,
        failed: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(running) = running else { return self.tell("window.busy", window, cx) };
        let name = folder_name(&root, &self.sidebar.drives);
        cx.spawn_in(window, async move |this, cx| {
            while let Some(news) = running.next().await {
                let update = this.update_in(cx, |this, window, cx| match news {
                    Locking::WaitsForWork => {
                        this.say("window.lock_failed", t_with("window.eject.waits", &name), window, cx)
                    }
                    Locking::Failed(_) => this.say("window.lock_failed", t(failed), window, cx),
                    // The list of drives shows it.
                    Locking::Done | Locking::Cancelled => {}
                });
                if update.is_err() {
                    return;
                }
            }
        })
        .detach();
    }
}

fn not_mounted(code: &str) -> &'static str {
    match code {
        "damaged" => "window.mount.damaged",
        "in_use" => "window.mount.in_use",
        "no_letter" => "window.mount.no_letter",
        "not_found" | "access_denied" | "no_app" => not_opened(code),
        _ => "window.mount.failed",
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/drive_tools.rs"]
mod tests;
