//! The pages that are a place of their own inside a pane.

use backend_core::navigation::Tool;
use backend_engine::operations::Task;
use gpui::{AnyView, App, AppContext, Entity, Focusable, Window};

use super::{
    changes::ChangesView, compare::CompareView, drives::DrivesView, duplicates::DuplicatesView, import::ImportView,
    places::PlacesView, side::SideView, space::SpaceView, sync::SyncView,
};
use crate::app::Run;

/// A page that is a place of its own in a pane, with Back and Forward, and the tool it was made for. A page that lies over
/// an open folder is a `CoverPage`.
#[derive(Clone)]
pub struct PanePage {
    tool: Tool,
    page: Page,
}

#[derive(Clone)]
enum Page {
    Drives(Entity<DrivesView>),
    Places(Entity<PlacesView>),
    Import(Entity<ImportView>),
    Changes(Entity<ChangesView>),
    Space(Entity<SpaceView>),
    Duplicates(Entity<DuplicatesView>),
    Compare(Entity<CompareView>),
    Side(Entity<SideView>),
    Sync(Entity<SyncView>),
}

impl PanePage {
    pub fn new(tool: Tool, run: Run, cx: &mut App) -> Self {
        let page = match &tool {
            Tool::ThisPc => Page::Drives(cx.new(|cx| DrivesView::new(run, cx))),
            Tool::Network | Tool::Libraries | Tool::ControlPanel => {
                Page::Places(cx.new(|cx| PlacesView::new(tool.clone(), run, cx)))
            }
            Tool::Import => Page::Import(cx.new(|cx| ImportView::new(run, cx))),
            Tool::Changes => Page::Changes(cx.new(|cx| ChangesView::new(run, cx))),
            Tool::Space(letter) => Page::Space(cx.new(|cx| SpaceView::new(*letter, run, cx))),
            Tool::Duplicates(folder) => Page::Duplicates(cx.new(|cx| DuplicatesView::new(folder.clone(), run, cx))),
            Tool::Compare(left, right) => {
                Page::Compare(cx.new(|cx| CompareView::new([left.clone(), right.clone()], run, cx)))
            }
            Tool::Sync(left, right) => Page::Sync(cx.new(|cx| SyncView::new([left.clone(), right.clone()], run, cx))),
            Tool::Files(left, right) => Page::Side(cx.new(|cx| SideView::new([left.clone(), right.clone()], cx))),
        };
        Self { tool, page }
    }

    pub fn tool(&self) -> &Tool {
        &self.tool
    }

    /// Whether the page is kept when the user goes to another place. What it found took a while.
    pub fn stays(&self) -> bool {
        self.tool.folder().is_some()
    }

    pub fn draw(&self) -> AnyView {
        match &self.page {
            Page::Drives(page) => page.clone().into(),
            Page::Places(page) => page.clone().into(),
            Page::Import(page) => page.clone().into(),
            Page::Changes(page) => page.clone().into(),
            Page::Space(page) => page.clone().into(),
            Page::Duplicates(page) => page.clone().into(),
            Page::Compare(page) => page.clone().into(),
            Page::Side(page) => page.clone().into(),
            Page::Sync(page) => page.clone().into(),
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let focus = match &self.page {
            Page::Import(page) => page.focus_handle(cx),
            Page::Duplicates(page) => page.focus_handle(cx),
            Page::Compare(page) => page.focus_handle(cx),
            Page::Side(page) => page.focus_handle(cx),
            Page::Sync(page) => page.focus_handle(cx),
            // The pane has the keyboard, and Tab leads into the page.
            Page::Drives(_) | Page::Places(_) | Page::Changes(_) | Page::Space(_) => return,
        };
        focus.focus(window, cx);
    }

    /// F5.
    pub fn refresh(&self, cx: &mut App) {
        match &self.page {
            Page::Import(page) => page.update(cx, ImportView::look_again),
            Page::Duplicates(page) => page.update(cx, DuplicatesView::look),
            Page::Compare(page) => page.update(cx, CompareView::look),
            Page::Side(page) => page.update(cx, SideView::look),
            Page::Sync(page) => page.update(cx, SyncView::refresh),
            // These follow what they show, or have a button to look again.
            Page::Drives(_) | Page::Places(_) | Page::Changes(_) | Page::Space(_) => {}
        }
    }

    /// Files were changed in the app, so the page may show some that are gone.
    pub fn work_ended(&self, task: &Task, cx: &mut App) {
        match &self.page {
            Page::Import(page) => {
                if matches!(task, Task::Import(_)) {
                    page.update(cx, ImportView::look_again);
                }
            }
            Page::Duplicates(page) => page.update(cx, |page, cx| page.work_ended(task, cx)),
            Page::Compare(page) => page.update(cx, |page, cx| page.work_ended(task, cx)),
            Page::Sync(page) => page.update(cx, |page, cx| page.work_ended(task, cx)),
            Page::Space(page) => page.update(cx, SpaceView::work_ended),
            // F5 reads the two files again, and the others list no files that this app changes.
            Page::Side(_) | Page::Drives(_) | Page::Places(_) | Page::Changes(_) => {}
        }
    }
}

/// The key of its name.
pub fn title(tool: &Tool) -> &'static str {
    match tool {
        Tool::ThisPc => "tools.this_pc.title",
        Tool::Network => "tools.network.title",
        Tool::Libraries => "tools.libraries.title",
        Tool::ControlPanel => "tools.control_panel.title",
        Tool::Import => "tools.import.title",
        Tool::Changes => "tools.changes.title",
        Tool::Space(_) => "tools.space.title",
        Tool::Duplicates(_) => "tools.duplicates",
        Tool::Compare(..) => "tools.compare",
        Tool::Files(..) => "tools.side",
        Tool::Sync(..) => "tools.sync",
    }
}

pub fn icon(tool: &Tool) -> &'static str {
    match tool {
        Tool::ThisPc => "monitor",
        Tool::Network => "network",
        Tool::Libraries => "folder",
        Tool::ControlPanel => "gear",
        Tool::Import => "download",
        Tool::Changes => "history",
        Tool::Space(_) => "storage",
        Tool::Duplicates(_) => "copy",
        Tool::Compare(..) | Tool::Files(..) => "split",
        Tool::Sync(..) => "refresh",
    }
}
