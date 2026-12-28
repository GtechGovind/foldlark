//! The frame of the properties window: what it is about, its pages and its buttons.

use backend_core::operations::edits::{Field, ON};
use backend_engine::properties::Value;
use gpui::{
    App, Context, Div, FontWeight, IntoElement, Role, SharedString, Stateful, Window, div, prelude::*, px, relative,
};
use gpui_component::{Disableable, WindowExt, scroll::ScrollableElement};

use super::{Page, Properties, TextBox};
use crate::{
    files::{kind_icon, words::Kind},
    menus,
    transfers::{self, sheet},
    ui::{
        controls::{icon_button, pressable, quiet, text_button},
        icons::icon,
        text::{t, t_with},
        theme::{colors, letters, sizes},
    },
};

const WIDTH: f32 = 620.;
const TOP: f32 = 90.;
/// Head, pages and buttons around the body.
const AROUND: f32 = 250.;
const BODY: f32 = 500.;
/// Names of facts, before their values.
const LABEL: f32 = 170.;

impl Properties {
    pub(super) fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        // The dialog keeps this view alive, and drops it when it closes.
        let owner = cx.entity();
        self.dialog = Some(window.open_dialog(cx, move |dialog, window, cx| {
            let _ = &owner;
            let body = (f32::from(window.viewport_size().height) - TOP - AROUND).clamp(160., BODY);
            // The window may be closing.
            let Ok((name, inside)) = this.update(cx, |this, cx| (this.title(), this.draw(body, cx))) else {
                return dialog;
            };
            let (on_enter, on_close) = (this.clone(), this.clone());
            sheet(dialog, WIDTH, 0., name, inside, cx)
                .margin_top(px(TOP))
                // A click beside it must not lose what was typed.
                .overlay_closable(false)
                .on_ok(move |_, window, cx| {
                    let _ = on_enter.update(cx, |this, cx| this.save(window, cx));
                    false
                })
                .on_close(move |_, _, cx| {
                    let _ = on_close.update(cx, |this, _| this.dialog = None);
                })
        }));
    }

    /// The name of one item, or how many there are.
    fn title(&self) -> String {
        match self.items.as_slice() {
            [one] => transfers::name(one),
            many => t_with("transfers.items", many.len()),
        }
    }

    fn draw(&mut self, body: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = match (self.failed, &self.facts) {
            (Some(code), _) => self.problem(code, cx).into_any_element(),
            (None, None) => note("properties.reading", cx).into_any_element(),
            (None, Some(_)) => match self.page {
                Page::General if self.is_drive() => self.drive_page(cx).into_any_element(),
                Page::General => self.general(cx).into_any_element(),
                Page::Details => self.details_page(cx).into_any_element(),
                Page::Safety => self.safety_page(cx),
                Page::Hood => self.hood_page(cx),
            },
        };
        div()
            .id("properties")
            .debug_selector(|| "properties".into())
            .flex()
            .flex_col()
            .child(self.head(cx))
            .when(self.failed.is_none(), |window| window.child(self.pages(cx)))
            .child(div().h(px(body)).overflow_y_scrollbar().child(div().px(px(26.)).py(px(12.)).child(page)))
            // Always in sight, because it says how far a change goes.
            .children(self.inside_switch(cx).map(|inside| div().px(px(26.)).child(inside)))
            .child(self.foot(cx))
    }

    fn head_kind(&self) -> Kind {
        match self.items.as_slice() {
            _ if self.facts.as_ref().is_some_and(|facts| facts.folders > 0 && facts.files == 0) => Kind::Folder,
            [one, ..] => Kind::of_ending(&one.extension().unwrap_or_default().to_string_lossy()),
            [] => Kind::Other,
        }
    }

    fn head(&self, cx: &Context<Self>) -> Div {
        let picture = if self.is_drive() {
            icon("drive", px(30.)).text_color(colors(cx).text).into_any_element()
        } else {
            kind_icon(self.head_kind(), 34., cx).into_any_element()
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(14.))
            .h(px(76.))
            .pl(px(26.))
            .pr(px(14.))
            .child(picture)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(letters(18., cx))
                    .font_weight(FontWeight(680.))
                    .child(self.title()),
            )
            .child(
                icon_button("properties-close", "close", t("properties.close"))
                    .debug_selector(|| "properties-close".into())
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
    }

    fn pages(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let has_details = self.details.iter().flatten().next().is_some();
        let pages = [
            (Page::General, "properties.page.general", true),
            (Page::Details, "properties.page.details", has_details),
            (Page::Safety, "properties.page.safety", self.items.len() == 1),
            (Page::Hood, "properties.page.hood", self.items.len() == 1),
        ];
        let pages = pages.into_iter().filter(|(_, _, is_there)| *is_there).map(|(page, label, _)| {
            let is_open = self.page == page;
            pressable(label, t(label), cx)
                .debug_selector(move || label.into())
                .role(Role::Tab)
                .aria_selected(is_open)
                .h(px(34.))
                .px(px(14.))
                .rounded(px(10.))
                .cursor_pointer()
                .font_weight(FontWeight(if is_open { 640. } else { 480. }))
                .when(is_open, |tab| tab.bg(colors.selected))
                .child(t(label))
                .on_click(cx.listener(move |this, _, window, cx| this.open_page(page, window, cx)))
        });
        div().id("properties-pages").role(Role::TabList).flex().flex_none().gap(px(4.)).px(px(18.)).children(pages)
    }

    fn foot(&self, cx: &Context<Self>) -> Div {
        let windows = match self.items.as_slice() {
            [one] => {
                let (item, run) = (one.clone(), self.run.clone());
                Some(
                    text_button("properties-windows", t("properties.windows"), false, cx)
                        .debug_selector(|| "properties-windows".into())
                        .on_click(move |_, window, cx| {
                            menus::show_windows_properties(item.clone(), run.clone(), window, cx);
                        }),
                )
            }
            _ => None,
        };
        let problem = self.is_wrong.then(|| {
            div()
                .id("properties-wrong")
                .role(Role::Alert)
                .aria_label(t("properties.only_a_number"))
                .text_color(colors(cx).danger)
                .child(t("properties.only_a_number"))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .px(px(20.))
            .pt(px(12.))
            .pb(px(20.))
            .children(windows)
            .child(div().flex_1())
            .children(problem)
            .child(
                text_button("properties-cancel", t("properties.cancel"), false, cx)
                    .debug_selector(|| "properties-cancel".into())
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .child(
                text_button("properties-save", t("properties.save"), true, cx)
                    .disabled(!self.can_save())
                    .debug_selector(|| "properties-save".into())
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
    }

    pub(super) fn problem(&self, code: &'static str, cx: &Context<Self>) -> impl IntoElement + use<> {
        let text = transfers::error(code);
        div()
            .id("properties-problem")
            .debug_selector(|| "properties-problem".into())
            .role(Role::Alert)
            .aria_label(text)
            .flex()
            .items_center()
            .gap(px(12.))
            .child(icon("warning", px(22.)).text_color(colors(cx).danger))
            .child(text)
    }
}

/// One line of quiet text in place of a page.
pub(super) fn note(key: &'static str, cx: &App) -> impl IntoElement + use<> {
    div().id(key).role(Role::Status).aria_label(t(key)).text_color(colors(cx).muted).child(t(key))
}

/// A fact to read. A screen reader gets it as one line.
pub(super) fn fact(label: &'static str, value: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let value = value.into();
    // A sign without width, so that no line ends after the letter of a drive.
    let shown = value.replacen(r":\", ":\u{2060}\\", 1);
    line(label, cx).role(Role::Label).aria_label(format!("{}: {value}", t(label))).child(
        div().flex_1().min_w_0().py(px(8.)).line_height(relative(1.4)).font_weight(FontWeight(520.)).child(shown),
    )
}

/// The name of a fact, with room for its value.
pub(super) fn line(label: &'static str, cx: &App) -> Stateful<Div> {
    div()
        .id(label)
        .flex()
        .items_center()
        .gap(px(14.))
        .min_h(px(38.))
        .text_size(px(sizes(cx).text))
        .child(div().w(px(LABEL)).flex_none().text_color(colors(cx).muted).child(t(label)))
}

/// Behind a box to type in.
pub(super) fn typing_box(cx: &App) -> Div {
    div().flex_1().min_w_0().h(px(34.)).px(px(10.)).flex().items_center().rounded(px(9.)).bg(quiet(cx))
}

/// Whether a switch is on. Different values count as off, so that one press turns all on.
pub(super) fn is_on(value: &Value) -> bool {
    value.text() == Some(ON)
}

impl Properties {
    /// The page for `details::is_text` fields and stars.
    fn details_page(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        match &self.details {
            None => note("properties.reading", cx).into_any_element(),
            Some(all) => div().children(all.iter().filter_map(|detail| self.detail(detail, cx))).into_any_element(),
        }
    }

    pub(super) fn text_box(&self, field: &Field) -> Option<&TextBox> {
        self.boxes.iter().find(|one| one.field == *field)
    }
}
