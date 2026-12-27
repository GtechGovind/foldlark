//! Pages that are neither a folder nor Home. Each is made anew when it is opened.

mod changes;
mod drives;
mod parts;
mod places;

use backend_core::navigation::Tool;
use gpui::{AnyView, App, AppContext, Window};

use crate::app::Run;

/// The key of its name.
pub fn title(tool: Tool) -> &'static str {
    match tool {
        Tool::ThisPc => "tools.this_pc.title",
        Tool::Network => "tools.network.title",
        Tool::Libraries => "tools.libraries.title",
        Tool::ControlPanel => "tools.control_panel.title",
        Tool::Changes => "tools.changes.title",
    }
}

pub fn icon(tool: Tool) -> &'static str {
    match tool {
        Tool::ThisPc => "monitor",
        Tool::Network => "network",
        Tool::Libraries => "folder",
        Tool::ControlPanel => "gear",
        Tool::Changes => "history",
    }
}

pub fn open(tool: Tool, run: Run, _window: &mut Window, cx: &mut App) -> AnyView {
    match tool {
        Tool::ThisPc => cx.new(|cx| drives::DrivesView::new(run, cx)).into(),
        Tool::Network | Tool::Libraries | Tool::ControlPanel => {
            cx.new(|cx| places::PlacesView::new(tool, run, cx)).into()
        }
        Tool::Changes => cx.new(|cx| changes::ChangesView::new(run, cx)).into(),
    }
}
