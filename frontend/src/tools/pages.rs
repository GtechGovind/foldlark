//! The pages that are neither a folder nor Home. Each is made anew when it is opened.

use backend_core::navigation::Tool;
use backend_engine::operations::Task;
use gpui::{AnyView, App, AppContext, Window};

use super::{changes, drives, import::ImportView, places, space};
use crate::app::Run;

/// The key of its name.
pub fn title(tool: Tool) -> &'static str {
    match tool {
        Tool::ThisPc => "tools.this_pc.title",
        Tool::Network => "tools.network.title",
        Tool::Libraries => "tools.libraries.title",
        Tool::ControlPanel => "tools.control_panel.title",
        Tool::Import => "tools.import.title",
        Tool::Changes => "tools.changes.title",
        Tool::Space(_) => "tools.space.title",
    }
}

pub fn icon(tool: Tool) -> &'static str {
    match tool {
        Tool::ThisPc => "monitor",
        Tool::Network => "network",
        Tool::Libraries => "folder",
        Tool::ControlPanel => "gear",
        Tool::Import => "download",
        Tool::Changes => "history",
        Tool::Space(_) => "storage",
    }
}

pub fn open(tool: Tool, run: Run, window: &mut Window, cx: &mut App) -> AnyView {
    match tool {
        Tool::ThisPc => cx.new(|cx| drives::DrivesView::new(run, cx)).into(),
        Tool::Network | Tool::Libraries | Tool::ControlPanel => {
            cx.new(|cx| places::PlacesView::new(tool, run, cx)).into()
        }
        Tool::Import => cx.new(|cx| ImportView::new(run, window, cx)).into(),
        Tool::Changes => cx.new(|cx| changes::ChangesView::new(run, cx)).into(),
        Tool::Space(letter) => cx.new(|cx| space::SpaceView::new(letter, run, cx)).into(),
    }
}

/// Files were deleted, moved or made. A page that lists some may have to look again.
pub fn work_ended(page: &AnyView, task: &Task, cx: &mut App) {
    if let (Task::Import(_), Ok(import)) = (task, page.clone().downcast::<ImportView>()) {
        import.update(cx, |import, cx| import.look_again(cx));
    }
    if let Ok(space) = page.clone().downcast::<space::SpaceView>() {
        space.update(cx, |space, cx| space.work_ended(cx));
    }
}
