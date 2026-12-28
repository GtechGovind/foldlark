//! What the panel, the questions and the history have in common.

use backend_engine::operations::Progress;
use gpui::{
    App, Div, ElementId, FontWeight, IntoElement, KeyDownEvent, Rgba, Role, SharedString, Stateful, Window, div,
    prelude::*, px, relative,
};
use gpui_component::{
    button::Button,
    dialog::{Dialog, DialogEntrance},
};

use crate::ui::{
    controls::{icon_button, pressable},
    icons::icon,
    theme::{colors, letters, shadow, sizes},
};

/// Text that a screen reader can stop at.
pub fn text(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div().id(id).role(Role::Label).aria_label(text.clone()).child(text)
}

/// A word in the accent that works like a button. `name` is for screen readers.
pub fn word(id: impl Into<ElementId>, word: &'static str, name: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    pressable(id, name, cx)
        .flex_none()
        .h(px(34.))
        .px(px(8.))
        .rounded(px(9.))
        .cursor_pointer()
        .text_color(colors(cx).accent_text)
        .font_weight(FontWeight(620.))
        .child(word)
}

/// How far work is, from 0 to 1.
pub fn part(now: &Progress) -> f32 {
    let (done, total) =
        if now.bytes_total > 0 { (now.bytes_done, now.bytes_total) } else { (now.items_done, now.items_total) };
    if total == 0 { 0. } else { (done as f64 / total as f64).min(1.) as f32 }
}

/// The line that fills up. Whoever shows it says the number in words.
pub fn bar(part: f32, height: f32, cx: &App) -> impl IntoElement + use<> {
    let colors = colors(cx);
    div()
        .h(px(height))
        .rounded(px(3.))
        .overflow_hidden()
        .bg(colors.line)
        .child(div().h_full().w(relative(part)).rounded(px(3.)).bg(colors.accent))
}

/// Gives a dialog of the component library our look. `name` is for screen readers.
pub fn sheet(
    dialog: Dialog,
    width: f32,
    padding: f32,
    name: impl Into<SharedString>,
    inside: impl IntoElement,
    cx: &App,
) -> Dialog {
    let colors = colors(cx);
    dialog
        .w(px(width))
        .close_button(false)
        .entrance(DialogEntrance::FadeSlide)
        .p(px(padding))
        .border_0()
        .rounded(px(22.))
        .bg(colors.panel)
        .shadow(shadow(true, cx))
        .text_color(colors.text)
        .text_size(px(sizes(cx).text))
        .child(div().id("sheet").role(Role::Group).aria_label(name).on_key_down(keep_enter).child(inside))
}

/// Enter presses the control with the focus. Without this it would also give the answer of the whole dialog.
fn keep_enter(event: &KeyDownEvent, _: &mut Window, cx: &mut App) {
    if event.keystroke.key == "enter" {
        cx.stop_propagation();
    }
}

/// The top of a question: its icon, the question itself and what it means.
pub fn question(name: &'static str, color: Rgba, title: String, meaning: String, cx: &App) -> impl IntoElement + use<> {
    let muted = colors(cx).muted;
    div().flex().gap(px(16.)).child(icon(name, px(26.)).text_color(color)).child(
        div()
            .flex_1()
            .min_w_0()
            .child(
                text("transfers-ask", title)
                    .text_size(letters(18., cx))
                    .line_height(relative(1.3))
                    .font_weight(FontWeight(680.)),
            )
            .when(!meaning.is_empty(), |words| {
                words.child(
                    text("transfers-ask-meaning", meaning).pt(px(6.)).line_height(relative(1.45)).text_color(muted),
                )
            }),
    )
}

/// One line of the panel, with its sign in front.
pub fn row(sign: impl IntoElement, behind: Option<Rgba>) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(13.))
        .py(px(11.))
        .pl(px(12.))
        .pr(px(8.))
        .rounded(px(12.))
        .when_some(behind, |row, color| row.bg(color))
        .child(sign)
}

pub fn small_button(id: impl Into<ElementId>, icon: &str, label: impl Into<SharedString>) -> Button {
    icon_button(id, icon, label).size(px(34.)).flex_none()
}
