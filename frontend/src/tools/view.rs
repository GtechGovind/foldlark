//! The page of a tool inside a pane, whichever tool it is.

use backend_core::navigation::Tool;
use backend_engine::operations::Task;
use gpui::{AnyView, App, AppContext, Entity, Focusable, Window};

use super::{compare::CompareView, duplicates::DuplicatesView, side::SideView, sync::SyncView};
use crate::{app::Run, ui::text::t};

/// A page that is a place of its own in a pane, with Back and Forward, and the tool it was made for. A page that lies over
/// an open folder is a `CoverPage`.
#[derive(Clone)]
pub struct PanePage {
    tool: Tool,
    page: Page,
}

#[derive(Clone)]
enum Page {
    Duplicates(Entity<DuplicatesView>),
    Compare(Entity<CompareView>),
    Side(Entity<SideView>),
    Sync(Entity<SyncView>),
}

impl PanePage {
    pub fn new(tool: Tool, run: Run, _: &mut Window, cx: &mut App) -> Self {
        let page = match &tool {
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

    pub fn draw(&self) -> AnyView {
        match &self.page {
            Page::Duplicates(page) => page.clone().into(),
            Page::Compare(page) => page.clone().into(),
            Page::Side(page) => page.clone().into(),
            Page::Sync(page) => page.clone().into(),
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let focus = match &self.page {
            Page::Duplicates(page) => page.focus_handle(cx),
            Page::Compare(page) => page.focus_handle(cx),
            Page::Side(page) => page.focus_handle(cx),
            Page::Sync(page) => page.focus_handle(cx),
        };
        focus.focus(window, cx);
    }

    /// F5.
    pub fn refresh(&self, cx: &mut App) {
        match &self.page {
            Page::Duplicates(page) => page.update(cx, DuplicatesView::look),
            Page::Compare(page) => page.update(cx, CompareView::look),
            Page::Side(page) => page.update(cx, SideView::look),
            Page::Sync(page) => page.update(cx, SyncView::refresh),
        }
    }

    /// Files were changed in the app, so the page may show some that are gone.
    pub fn work_ended(&self, task: &Task, cx: &mut App) {
        match &self.page {
            Page::Duplicates(page) => page.update(cx, |page, cx| page.work_ended(task, cx)),
            Page::Compare(page) => page.update(cx, |page, cx| page.work_ended(task, cx)),
            Page::Sync(page) => page.update(cx, |page, cx| page.work_ended(task, cx)),
            // F5 reads the files again.
            Page::Side(_) => {}
        }
    }
}

pub fn title(tool: &Tool) -> &'static str {
    match tool {
        Tool::Duplicates(_) => t("tools.duplicates"),
        Tool::Compare(..) => t("tools.compare"),
        Tool::Files(..) => t("tools.side"),
        Tool::Sync(..) => t("tools.sync"),
    }
}

pub fn tool_icon(tool: &Tool) -> &'static str {
    match tool {
        Tool::Duplicates(_) => "copy",
        Tool::Compare(..) | Tool::Files(..) => "split",
        Tool::Sync(..) => "refresh",
    }
}
