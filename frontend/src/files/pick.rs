//! The bar that selects every row with a name, a type or a date.

use std::time::SystemTime;

use backend_core::items::{Filter, Item, ItemKind, Today};
use gpui::{
    App, AppContext, Context, Div, Entity, Focusable, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::{
    Disableable, Sizable,
    input::{Input, InputEvent, InputState},
};

use super::{FolderView, words::Kind};
use crate::{
    menus::{self, Menu, Row},
    ui::{
        controls::{component_icon, icon_button, text_button},
        icons::icon,
        text::{number, t, t_with},
        theme::colors,
    },
};

pub struct PickBar {
    pub(super) input: Entity<InputState>,
    pub(super) kind: PickKind,
    /// Changed in this many last days.
    pub(super) days: Option<i64>,
    found: Result<Vec<usize>, BadRegex>,
    _events: [Subscription; 2],
}

/// The regex is not finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BadRegex;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PickKind {
    #[default]
    Any,
    Folders,
    Files,
    Pictures,
    Videos,
    Sound,
    Documents,
    Code,
    Archives,
    Programs,
}

const KINDS: [(PickKind, &str); 10] = [
    (PickKind::Any, "files.pick.type.any"),
    (PickKind::Folders, "files.pick.type.folders"),
    (PickKind::Files, "files.pick.type.files"),
    (PickKind::Pictures, "files.pick.type.pictures"),
    (PickKind::Videos, "files.pick.type.videos"),
    (PickKind::Sound, "files.pick.type.sound"),
    (PickKind::Documents, "files.pick.type.documents"),
    (PickKind::Code, "files.pick.type.code"),
    (PickKind::Archives, "files.pick.type.archives"),
    (PickKind::Programs, "files.pick.type.programs"),
];

const DATES: [(Option<i64>, &str); 5] = [
    (None, "files.pick.date.any"),
    (Some(1), "files.pick.date.today"),
    (Some(7), "files.pick.date.week"),
    (Some(30), "files.pick.date.month"),
    (Some(365), "files.pick.date.year"),
];

impl PickKind {
    fn fits(self, item: &Item) -> bool {
        let kind = Kind::of(item);
        match self {
            Self::Any => true,
            Self::Folders => item.kind == ItemKind::Folder,
            Self::Files => item.kind == ItemKind::File,
            Self::Pictures => kind == Kind::Image,
            Self::Videos => kind == Kind::Video,
            Self::Sound => kind == Kind::Sound,
            Self::Documents => {
                matches!(kind, Kind::Document | Kind::Text | Kind::Slides | Kind::Sheet | Kind::Pdf)
            }
            Self::Code => kind == Kind::Code,
            Self::Archives => kind == Kind::Archive,
            Self::Programs => kind == Kind::App,
        }
    }
}

impl FolderView {
    /// Opens the bar, or puts the keyboard back in it.
    pub(super) fn open_pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pick.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("files.pick.name")));
            let typed = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => this.pick_again(cx),
                InputEvent::PressEnter { .. } => this.pick(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            });
            let (this, box_focus) = (cx.weak_entity(), input.read(cx).focus_handle(cx));
            // The text box would keep Escape for itself.
            let escape = cx.intercept_keystrokes(move |event, window, cx| {
                if event.keystroke.key == "escape" && box_focus.is_focused(window) {
                    cx.stop_propagation();
                    // The pane may be closing.
                    let _ = this.update(cx, |this, cx| this.close_pick(window, cx));
                }
            });
            self.pick = Some(PickBar {
                input,
                kind: PickKind::Any,
                days: None,
                found: Ok(Vec::new()),
                _events: [typed, escape],
            });
        }
        if let Some(bar) = &self.pick {
            bar.input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            });
        }
        self.pick_again(cx);
    }

    pub(super) fn close_pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pick = None;
        self.focus(window, cx);
        cx.notify();
    }

    /// Looks for the rows that fit. Call it after every change of the bar and of the rows.
    pub(super) fn pick_again(&mut self, cx: &mut Context<Self>) {
        let Some(bar) = &self.pick else { return };
        let text = bar.input.read(cx).value();
        let found = if text.trim().is_empty() && bar.kind == PickKind::Any && bar.days.is_none() {
            // Nothing is asked for yet.
            Ok(Vec::new())
        } else {
            let (kind, days, items) = (bar.kind, bar.days, &self.rows.items);
            let today = Today::new(SystemTime::now(), self.clock_offset);
            Filter::new(&text).map_err(|_| BadRegex).map(|filter| {
                let fits = |at: &usize| {
                    let item = &items[*at];
                    kind.fits(item)
                        && days.is_none_or(|days| today.is_within(days, item.modified))
                        && filter.fits(&item.name)
                };
                self.rows.visible.iter().copied().filter(fits).collect()
            })
        };
        if let Some(bar) = &mut self.pick {
            bar.found = found;
        }
        cx.notify();
    }

    /// Selects what fits, beside what is selected already, and goes to the first one.
    pub(super) fn pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok(found)) = self.pick.as_ref().map(|bar| &bar.found) else { return };
        let Some(&first) = found.first() else { return };
        self.selection.add(found.iter().copied());
        if let Some(row) = self.row_of(first) {
            self.reveal(row);
        }
        self.selection_changed(cx);
        self.close_pick(window, cx);
    }

    pub(super) fn pick_bar(&self, bar: &PickBar, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let count = bar.found.as_ref().map_or(0, Vec::len);
        let hint = match &bar.found {
            Err(BadRegex) => t("files.filter.unfinished").to_owned(),
            Ok(_) if count == 1 => t("files.pick.one").to_owned(),
            Ok(_) => t_with("files.pick.found", number(count)),
        };
        // What is selected already stays so.
        let select = if self.selection.count() == 0 { "files.pick.select" } else { "files.pick.add" };
        let kind = KINDS.iter().find(|(kind, _)| *kind == bar.kind).map_or("", |(_, label)| label);
        let days = DATES.iter().find(|(days, _)| *days == bar.days).map_or("", |(_, label)| label);
        div()
            .id("pick")
            .role(Role::Search)
            .aria_label(t("files.pick"))
            .flex_none()
            .min_h(px(44.))
            .mx(px(self.edge()))
            .mb(px(6.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .pl(px(12.))
            .pr(px(4.))
            .py(px(4.))
            .rounded(px(11.))
            .border_2()
            .border_color(colors.accent)
            .child(icon("check", px(19.)).text_color(colors.accent_text))
            .child(
                Input::new(&bar.input)
                    .aria_label(t("files.pick.name"))
                    .appearance(false)
                    .px_0()
                    .text_size(px(self.text))
                    .font_weight(gpui::FontWeight(560.))
                    .min_w(px(150.))
                    .flex_1(),
            )
            .child(self.pick_menu("pick-type", kind, KINDS, |bar, kind| bar.kind = kind, cx))
            .child(self.pick_menu("pick-date", days, DATES, |bar, days| bar.days = days, cx))
            .child(
                div()
                    .id("pick-hint")
                    .role(Role::Status)
                    .aria_label(hint.clone())
                    .flex_none()
                    .text_size(px(self.text - 1.))
                    .text_color(colors.muted)
                    .child(hint),
            )
            .child(
                text_button("pick-select", t(select), true, cx)
                    .small()
                    .disabled(count == 0)
                    .on_click(cx.listener(|this, _, window, cx| this.pick(window, cx))),
            )
            .child(
                icon_button("close-pick", "close", t("files.pick.close"))
                    .size(px(30.))
                    .on_click(cx.listener(|this, _, window, cx| this.close_pick(window, cx))),
            )
    }

    /// A button that shows the chosen value and opens a menu with all of them.
    fn pick_menu<T: Copy + PartialEq + 'static, const N: usize>(
        &self,
        id: &'static str,
        now: &'static str,
        values: [(T, &'static str); N],
        set: fn(&mut PickBar, T),
        cx: &mut Context<Self>,
    ) -> Div {
        let (this, run) = (cx.weak_entity(), self.run.clone());
        let button = text_button(id, t(now), false, cx).small().icon(component_icon("chevron-down")).on_click(
            move |_, window, cx| {
                let row = |(value, label): (T, &'static str)| {
                    let this = this.clone();
                    let choose = move |_: &mut Window, cx: &mut App| {
                        // The pane may be closed by now.
                        let _ = this.update(cx, |this, cx| {
                            if let Some(bar) = &mut this.pick {
                                set(bar, value);
                            }
                            this.pick_again(cx);
                        });
                    };
                    Row { icon: None, ..Row::run("", label, choose) }.checked(label == now)
                };
                let menu = Menu::new(vec![values.map(row).into()]);
                menus::open(menu, window.mouse_position(), run.clone(), window, cx);
            },
        );
        div().flex_none().child(button)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/files/pick.rs"]
mod tests;
