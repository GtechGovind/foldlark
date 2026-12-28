//! The sidebar of a small window: icons only. Pins and drives open in a list beside them.

use backend_core::{
    actions::ActionId,
    navigation::{Place, Tool},
};
use gpui::{
    AnyElement, Context, Div, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, anchored, deferred, div, point,
    prelude::FluentBuilder, px,
};

use super::rows::opens;
use crate::tools;
use crate::ui::{
    controls::{pressable, with_shortcut},
    icons::icon,
    text::t,
    theme::{colors, sizes, small_shadow},
};
use crate::window::MainWindow;

const WIDTH: f32 = 44.;

/// What a list beside the rail shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Pinned,
    Drives,
    Organised,
    Elsewhere,
}

/// The open list and its keyboard focus.
pub struct Popup {
    pub list: List,
    focus: FocusHandle,
}

/// One button of the rail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Home,
    Downloads,
    Photos,
    RecycleBin,
    Pinned,
    Drives,
    Organised,
    Elsewhere,
    Settings,
}

impl MainWindow {
    pub(in crate::window) fn rail(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let here = self.spot();
        let place = |spot, name, label, place, cx: &mut Context<Self>| {
            opens(self.rail_button(name, t(label), here == Some(spot), cx), place, cx)
        };
        let downloads = self.sidebar.downloads.clone().map(Place::Folder);
        div()
            .id("rail")
            .role(Role::Navigation)
            .aria_label(t("window.places"))
            .w(px(WIDTH))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(super::has_home(cx).then(|| place(Spot::Home, "home", "window.home", Place::Home, cx)))
            .children(downloads.map(|folder| place(Spot::Downloads, "download", "window.downloads", folder, cx)))
            .child(place(Spot::Photos, "image", "window.photos", Place::Photos, cx))
            .child(place(Spot::RecycleBin, "trash", "window.recycle_bin", Place::RecycleBin, cx))
            .children(self.shelf_place(true, cx))
            .child(self.list_button(List::Pinned, "pin", "window.section.pinned", here == Some(Spot::Pinned), cx))
            .child(self.list_button(List::Drives, "drive", "window.section.drives", here == Some(Spot::Drives), cx))
            .children((!tools::now(cx).lists.is_empty()).then(|| {
                self.list_button(List::Organised, "tag", "window.section.organised", here == Some(Spot::Organised), cx)
            }))
            .child(self.list_button(
                List::Elsewhere,
                "network",
                "window.section.elsewhere",
                here == Some(Spot::Elsewhere),
                cx,
            ))
            .child(div().flex_1())
            .child(
                self.rail_button("share", with_shortcut(t("action.share"), ActionId::Share, cx), false, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.run_action(ActionId::Share, window, cx))),
            )
            .child(
                self.rail_button(
                    "gear",
                    with_shortcut(t("window.open_settings"), ActionId::OpenSettings, cx),
                    here == Some(Spot::Settings),
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| this.run_action(ActionId::OpenSettings, window, cx))),
            )
    }

    /// Which button stands for the place on screen. A folder belongs to its drive, unless it has its own button.
    pub(in crate::window) fn spot(&self) -> Option<Spot> {
        Some(match &self.active_panes()?.active().current().place {
            Place::Home => Spot::Home,
            Place::Settings => Spot::Settings,
            Place::RecycleBin => Spot::RecycleBin,
            Place::Photos | Place::Tool(Tool::Import) => Spot::Photos,
            Place::List(_) => Spot::Organised,
            Place::Tool(_) => return None,
            Place::Folder(folder) if self.sidebar.downloads.as_ref() == Some(folder) => Spot::Downloads,
            Place::Folder(folder) if self.sidebar.pins.iter().any(|pin| pin.path == *folder) => Spot::Pinned,
            Place::Folder(folder) if self.is_elsewhere(folder) => Spot::Elsewhere,
            Place::Folder(_) => Spot::Drives,
        })
    }

    fn list_button(
        &self,
        list: List,
        name: &'static str,
        label: &'static str,
        is_here: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let popup = self.sidebar.popup.as_ref().filter(|popup| popup.list == list);
        div()
            .relative()
            .flex_none()
            .child(
                self.rail_button(name, t(label), is_here || popup.is_some(), cx)
                    .aria_expanded(popup.is_some())
                    .on_click(cx.listener(move |this, _, window, cx| this.open_list(list, window, cx))),
            )
            .children(popup.map(|popup| self.popup(popup, label, cx)))
    }

    pub(in crate::window) fn rail_button(
        &self,
        name: &'static str,
        label: impl Into<SharedString>,
        is_here: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let (colors, label) = (colors(cx), label.into());
        pressable(name, label.clone(), cx)
            .aria_selected(is_here)
            .size(px(WIDTH))
            .flex_none()
            .justify_center()
            .rounded(px(10.))
            .cursor_pointer()
            // It would lie over the open list.
            .when(self.sidebar.popup.is_none(), |button| {
                button.tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(label.clone()).build(window, cx))
            })
            .map(
                |button| {
                    if is_here { button.bg(colors.selected) } else { button.hover(|button| button.bg(colors.raised)) }
                },
            )
            .child(icon(name, px(20.)).text_color(colors.text))
    }

    pub(in crate::window) fn open_list(&mut self, list: List, window: &mut Window, cx: &mut Context<Self>) {
        // Its place in the keyboard order is in front of its rows, but Tab does not stop on it.
        let focus = cx.focus_handle().tab_index(0).tab_stop(false);
        focus.focus(window, cx);
        self.sidebar.popup = Some(Popup { list, focus });
        cx.notify();
    }

    fn close_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar.popup = None;
        self.focus_pane(window, cx);
        cx.notify();
    }

    fn popup(&self, popup: &Popup, label: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let rows: Vec<AnyElement> = match popup.list {
            List::Pinned => (0..self.sidebar.pins.len())
                .filter_map(|at| self.pin_link(at, cx).map(IntoElement::into_any_element))
                .collect(),
            List::Organised => tools::now(cx).lists.iter().map(|list| self.list_row(list, cx)).collect(),
            List::Drives => self.drive_rows(cx),
            List::Elsewhere => self.elsewhere_rows(cx),
        };
        let nothing = rows.is_empty().then(|| {
            let text = t("window.section.empty");
            div().id("empty").role(Role::Label).aria_label(text).p(px(12.)).text_color(colors.muted).child(text)
        });
        let list = div()
            .id("place-list")
            .role(Role::Group)
            .aria_label(t(label))
            .track_focus(&popup.focus)
            .occlude()
            .w(px(260.))
            .max_h(px(420.))
            .overflow_y_scroll()
            .p(px(8.))
            .flex()
            .flex_col()
            .rounded(px(16.))
            .bg(colors.panel)
            .shadow(small_shadow(cx))
            .text_color(colors.text)
            .text_size(px(sizes(cx).text))
            .on_key_down(cx.listener(Self::on_list_key))
            .children(rows)
            .children(nothing);
        // Under the list and over the rest of the window, so a click anywhere else only closes it.
        let around = div().size_full().occlude().on_any_mouse_down(cx.listener(|this, _, window, cx| {
            this.close_list(window, cx);
        }));
        div()
            .absolute()
            .top_0()
            .left(px(WIDTH + 8.))
            .child(deferred(anchored().position(point(px(0.), px(0.))).child(around.w(px(9999.)).h(px(9999.)))))
            .child(deferred(anchored().snap_to_window_with_margin(px(8.)).child(list)).with_priority(1))
    }

    /// The arrows and Tab go round in the list, and Escape closes it.
    fn on_list_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(focus) = self.sidebar.popup.as_ref().map(|popup| popup.focus.clone()) else { return };
        match (event.keystroke.key.as_str(), event.keystroke.modifiers.shift) {
            ("escape", _) => self.close_list(window, cx),
            ("down", _) | ("tab", false) => {
                window.focus_next(cx);
                if !focus.contains_focused(window, cx) {
                    focus.focus(window, cx);
                    window.focus_next(cx);
                }
            }
            ("up", _) | ("tab", true) => {
                window.focus_prev(cx);
                if !focus.contains_focused(window, cx) {
                    focus.focus(window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/window/sidebar/rail.rs"]
mod tests;
