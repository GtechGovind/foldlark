//! Pages that are neither a folder nor Home. Each is made anew when it is opened.

mod changes;
mod drives;
mod parts;
mod places;
mod space;
mod space_lists;
mod space_map;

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
        Tool::Space(_) => "tools.space.title",
    }
}

pub fn icon(tool: Tool) -> &'static str {
    match tool {
        Tool::ThisPc => "monitor",
        Tool::Network => "network",
        Tool::Libraries => "folder",
        Tool::ControlPanel => "gear",
        Tool::Changes => "history",
        Tool::Space(_) => "storage",
    }
}

pub fn open(tool: Tool, run: Run, _window: &mut Window, cx: &mut App) -> AnyView {
    match tool {
        Tool::ThisPc => cx.new(|cx| drives::DrivesView::new(run, cx)).into(),
        Tool::Network | Tool::Libraries | Tool::ControlPanel => {
            cx.new(|cx| places::PlacesView::new(tool, run, cx)).into()
        }
        Tool::Changes => cx.new(|cx| changes::ChangesView::new(run, cx)).into(),
        Tool::Space(letter) => cx.new(|cx| space::SpaceView::new(letter, run, cx)).into(),
    }
}

/// Files were deleted, moved or made. A page that lists some may have to look again.
pub fn work_ended(page: &AnyView, cx: &mut App) {
    if let Ok(space) = page.clone().downcast::<space::SpaceView>() {
        space.update(cx, |space, cx| space.work_ended(cx));
    }
}

mod archive;
pub mod properties;
pub mod scan;
pub mod versions;

pub use archive::make_archive;
