//! The buttons above the files, in the order the user gave them. What has no room moves into the menu with the
//! three dots.

use backend_core::{
    actions::{ActionId, Situation},
    settings::{Tool, ViewAs, tools},
};
use gpui::{AnyElement, Context, IntoElement, Styled, div, prelude::FluentBuilder, px};

use super::{MainWindow, head::opens, touch_bar};
use crate::{
    app::Backend,
    menus::{self, Menu, Row},
    search::sign_of,
    ui::{
        controls::{component_icon, icon_button, text_button},
        text::t,
        theme::{colors, letters},
        touch,
    },
};

/// Below this width only what is done most stays outside the menu.
const ROOM: f32 = 800.;
/// For the name of the folder and the counts.
const NAME: f32 = 260.;
const BUTTON: f32 = 38.;
const GAP: f32 = 10.;
const NEW: f32 = 96.;

impl MainWindow {
    pub(super) fn tools(&self, width: f32, view_as: ViewAs, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut all = tools(&Backend::engine(cx).settings.read(|settings| settings.toolbar.clone()));
        // For fingers these are in the bar at the bottom.
        if touch::is_on() {
            all.retain(|tool| !matches!(tool, Tool::Action(id) if touch_bar::EDIT.contains(id)));
        }
        // Larger letters need more room for the name and for New.
        let words = NAME + NEW;
        let (shown, rest) = divide(all, width + words - f32::from(letters(words, cx)));
        let more = (!rest.is_empty()).then(|| self.more_button(rest, cx));
        // In front of New, or at the end when there is no New.
        let at = shown.iter().position(|tool| *tool == Tool::New).unwrap_or(shown.len());
        let mut buttons: Vec<_> = shown.into_iter().map(|tool| self.tool_button(tool, view_as, cx)).collect();
        if let Some(more) = more {
            buttons.insert(at, more);
        }
        buttons
    }

    pub(super) fn tool_button(&self, tool: Tool, view_as: ViewAs, cx: &mut Context<Self>) -> AnyElement {
        match tool {
            Tool::Gap => div().w(px(GAP)).flex_none().into_any_element(),
            Tool::Arrange => {
                let button = icon_button("arrange", "sort", t("window.tool.arrange"));
                opens(button, cx, |this, cx| menus::arrange_menu(&this.shown(cx)))
            }
            Tool::New => {
                let button = text_button("new", t("window.tool.new"), true, cx).icon(component_icon("plus"));
                opens(button, cx, |_, _| menus::new_menu())
            }
            Tool::Action(id) => {
                let is_on = self.is_on(id, view_as, cx);
                let selected = colors(cx).selected;
                self.action_button(sign_of(id), id.action().name, id, cx)
                    .when_some(is_on, |button, is_on| button.toggled(is_on))
                    .when(is_on == Some(true), |button| button.bg(selected))
                    .into_any_element()
            }
        }
    }

    /// `None` when it is not something that is on or off.
    fn is_on(&self, id: ActionId, view_as: ViewAs, cx: &Context<Self>) -> Option<bool> {
        let settings = &Backend::engine(cx).settings;
        match id {
            // These two stand for their relatives, which usually have no button.
            ActionId::ViewDetails => Some(matches!(view_as, ViewAs::Rows | ViewAs::Names | ViewAs::Columns)),
            ActionId::ViewIcons => Some(matches!(view_as, ViewAs::Icons | ViewAs::Tiles)),
            ActionId::ViewNames => Some(view_as == ViewAs::Names),
            ActionId::ViewTiles => Some(view_as == ViewAs::Tiles),
            ActionId::ViewColumns => Some(view_as == ViewAs::Columns),
            ActionId::SplitPanes => Some(self.active_panes()?.has_two_columns()),
            ActionId::SplitDown => Some(self.active_panes()?.is_split_down()),
            ActionId::ShowDetails => Some(settings.read(|settings| settings.show_details)),
            ActionId::ShowHidden => Some(settings.read(|settings| settings.show_hidden)),
            ActionId::ShowSystem => Some(settings.read(|settings| settings.show_protected)),
            ActionId::ShowEndings => Some(settings.read(|settings| settings.show_endings)),
            _ => None,
        }
    }

    /// Every tool that the window has no room for.
    fn more_button(&self, rest: Vec<Tool>, cx: &mut Context<Self>) -> AnyElement {
        opens(icon_button("more", "more", t("window.tool.more")), cx, move |this, cx| {
            let now = this.situation(true, cx);
            let groups = rest.split(|tool| *tool == Tool::Gap);
            Menu::new(
                groups.map(|group| group.iter().filter_map(|tool| this.row_of(*tool, &now, cx)).collect()).collect(),
            )
        })
    }

    fn row_of(&self, tool: Tool, now: &Situation, cx: &Context<Self>) -> Option<Row> {
        match tool {
            Tool::Action(id) => Some(Row::action(id, sign_of(id), id.action().name, now)),
            Tool::Arrange => Some(Row::sub("sort", "window.tool.arrange", menus::arrange_menu(&self.shown(cx)))),
            Tool::New => Some(Row::sub("plus", "window.tool.new", menus::new_menu())),
            Tool::Gap => None,
        }
    }
}

/// What is shown, and what goes into the menu.
fn divide(all: Vec<Tool>, width: f32) -> (Vec<Tool>, Vec<Tool>) {
    let size = |tool: &Tool| match tool {
        Tool::Gap => GAP,
        Tool::New => NEW,
        _ => touch::target(BUTTON),
    };
    let room = width - NAME;
    if width >= ROOM && all.iter().map(size).sum::<f32>() <= room {
        return (all, Vec::new());
    }
    if width < ROOM {
        let stays = |tool: &Tool| matches!(tool, Tool::New | Tool::Action(ActionId::Copy | ActionId::Delete));
        // Both parts keep the gaps, and a gap at an end shows nothing.
        let shown = all.iter().copied().filter(stays).collect();
        let rest = all.into_iter().filter(|tool| !stays(tool)).collect();
        return (shown, without_loose_gaps(rest));
    }
    let new = if all.contains(&Tool::New) { NEW } else { 0. };
    let mut left = room - touch::target(BUTTON) - new;
    let (mut shown, mut rest) = (Vec::new(), Vec::new());
    for tool in all {
        if tool != Tool::New {
            left -= size(&tool);
        }
        if tool == Tool::New || left >= 0. { shown.push(tool) } else { rest.push(tool) }
    }
    (shown, without_loose_gaps(rest))
}

/// Nothing at all when only gaps are left.
fn without_loose_gaps(tools: Vec<Tool>) -> Vec<Tool> {
    if tools.iter().all(|tool| *tool == Tool::Gap) { Vec::new() } else { tools }
}

#[cfg(test)]
#[path = "../../tests/unit/window/toolbar.rs"]
mod tests;
