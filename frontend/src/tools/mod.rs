//! Pages that are neither a folder nor Home. Each is made anew when it is opened.

mod changes;
mod parts;

use backend_core::navigation::Tool;
use gpui::{AnyView, App, AppContext, Window};

use crate::app::Run;

/// The key of its name.
pub fn title(tool: Tool) -> &'static str {
    match tool {
        Tool::Changes => "tools.changes.title",
    }
}

pub fn icon(tool: Tool) -> &'static str {
    match tool {
        Tool::Changes => "history",
    }
}

pub fn open(tool: Tool, run: Run, _window: &mut Window, cx: &mut App) -> AnyView {
    match tool {
        Tool::Changes => cx.new(|cx| changes::ChangesView::new(run, cx)).into(),
    }
}
