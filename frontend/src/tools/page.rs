//! What all pages of the tools have: a head, a message in the middle, and a line at the bottom.

use gpui::{AnyElement, App, Div, FontWeight, Role, SharedString, Stateful, div, prelude::*, px};
use gpui_component::button::Button;

use crate::{
    transfers::parts::{bar, text},
    ui::{icons::icon, theme::colors},
};

/// The room at both sides.
pub const SIDE: f32 = 24.;

/// The name of the page and what it is about, with its buttons at the right.
pub fn head(title: &'static str, about: impl Into<SharedString>, buttons: Vec<AnyElement>, cx: &App) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .px(px(SIDE))
        .py(px(14.))
        .child(
            div()
                .flex_1()
                .min_w(px(180.))
                .child(
                    div()
                        .id("tool-title")
                        .role(Role::Heading)
                        .aria_label(title)
                        .text_size(px(24.))
                        .font_weight(FontWeight(680.))
                        .child(title),
                )
                .child(text("tool-about", about).truncate().text_color(colors(cx).muted)),
        )
        .children(buttons)
}

/// A sign and a sentence where the list would be, with what the user can do about it.
pub fn message(sign: &'static str, says: impl Into<SharedString>, buttons: Vec<Button>, cx: &App) -> Stateful<Div> {
    let says = says.into();
    div()
        .id("tool-message")
        .role(Role::Status)
        .aria_label(says.clone())
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .px(px(SIDE))
        .pb(px(36.))
        .child(icon(sign, px(40.)).text_color(colors(cx).muted))
        .child(div().max_w(px(340.)).text_center().text_size(px(16.)).font_weight(FontWeight(640.)).child(says))
        .child(div().flex().flex_wrap().justify_center().gap(px(10.)).mt(px(8.)).children(buttons))
}

/// Work that runs. `part` is from 0 to 1, or `None` while nobody knows how much there is.
pub fn progress(says: impl Into<SharedString>, part: Option<f32>, stop: Button, cx: &App) -> Stateful<Div> {
    let says = says.into();
    div()
        .id("tool-progress")
        .role(Role::Status)
        .aria_label(says.clone())
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(14.))
        .px(px(SIDE))
        .pb(px(36.))
        .child(div().text_size(px(16.)).font_weight(FontWeight(640.)).child(says))
        .children(part.map(|part| div().w_full().max_w(px(340.)).child(bar(part, 6., cx))))
        .child(stop)
}

/// The line below the list: what would happen, and the button that does it.
pub fn foot(says: impl Into<SharedString>, buttons: Vec<Button>) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .px(px(SIDE))
        .py(px(12.))
        .child(text("tool-sum", says).role(Role::Status).flex_1().min_w(px(160.)))
        .children(buttons)
}
