//! The page of a tool inside a pane, whichever tool it is.

use backend_core::navigation::Tool;
use backend_engine::operations::Task;
use gpui::{AnyView, App, AppContext, Entity, Focusable, Window};

use super::duplicates::DuplicatesView;
use crate::{app::Run, ui::text::t};

/// A page with the tool it was made for.
#[derive(Clone)]
pub struct ToolView {
    tool: Tool,
    page: Page,
}

#[derive(Clone)]
enum Page {
    Duplicates(Entity<DuplicatesView>),
}

impl ToolView {
    pub fn new(tool: Tool, run: Run, _: &mut Window, cx: &mut App) -> Self {
        let page = match &tool {
            Tool::Duplicates(folder) => Page::Duplicates(cx.new(|cx| DuplicatesView::new(folder.clone(), run, cx))),
        };
        Self { tool, page }
    }

    pub fn tool(&self) -> &Tool {
        &self.tool
    }

    pub fn draw(&self) -> AnyView {
        match &self.page {
            Page::Duplicates(page) => page.clone().into(),
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let focus = match &self.page {
            Page::Duplicates(page) => page.focus_handle(cx),
        };
        focus.focus(window, cx);
    }

    /// F5.
    pub fn refresh(&self, cx: &mut App) {
        match &self.page {
            Page::Duplicates(page) => page.update(cx, DuplicatesView::look),
        }
    }

    /// Files were changed in the app, so the page may show some that are gone.
    pub fn work_ended(&self, task: &Task, cx: &mut App) {
        match &self.page {
            Page::Duplicates(page) => page.update(cx, |page, cx| page.work_ended(task, cx)),
        }
    }
}

pub fn title(tool: &Tool) -> &'static str {
    match tool {
        Tool::Duplicates(_) => t("tools.duplicates"),
    }
}

pub fn tool_icon(tool: &Tool) -> &'static str {
    match tool {
        Tool::Duplicates(_) => "copy",
    }
}
