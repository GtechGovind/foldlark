//! Mounts disk images and opens the tools of Windows for a drive.

use backend_core::{items::ItemPath, navigation::Place};
use backend_engine::{
    Running,
    drive_tools::{DriveTool, Mounting},
};
use gpui::{Context, Window};

use super::{MainWindow, going::Step, words::not_opened};
use crate::app::Backend;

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
