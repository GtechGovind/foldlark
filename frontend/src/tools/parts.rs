//! What all tool pages share: the frame with its name, a short note, and placeholders.

use backend_core::navigation::Tool;
use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Role, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::ui::{
    controls::quiet,
    motion,
    text::t,
    theme::{colors, sizes},
};

/// The page with its name, and at the right of it `tools`.
pub fn page(tool: Tool, tools: Vec<AnyElement>, cx: &App) -> Stateful<Div> {
    let title = t(super::pages::title(tool));
    let head = div()
        .min_h(px(68.))
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .id("tool-title")
                .role(Role::Heading)
                .aria_label(title)
                .flex_1()
                .min_w(px(160.))
                .text_size(px(sizes(cx).text + 10.))
                .font_weight(FontWeight(680.))
                .child(title),
        )
        .children(tools);
    div()
        .id(super::pages::title(tool))
        .role(Role::Group)
        .aria_label(title)
        .size_full()
        .flex()
        .flex_col()
        .pl(px(24.))
        .pr(px(14.))
        .text_color(colors(cx).text)
        .text_size(px(sizes(cx).text))
        .child(head)
}

/// Lets the arrow keys walk from row to row, like Tab.
pub fn arrows(page: Stateful<Div>) -> Stateful<Div> {
    page.on_key_down(|event: &KeyDownEvent, window, cx| {
        match event.keystroke.key.as_str() {
            "down" => window.focus_next(cx),
            "up" => window.focus_prev(cx),
            _ => return,
        }
        cx.stop_propagation();
    })
}

/// One line that a screen reader says by itself when it appears.
pub fn note(text: impl Into<gpui::SharedString>, cx: &App) -> Stateful<Div> {
    let text = text.into();
    div()
        .id("tool-note")
        .role(Role::Status)
        .aria_label(text.clone())
        .flex_none()
        .py(px(10.))
        .text_color(colors(cx).muted)
        .child(text)
}

/// Grey bars where rows will be.
pub fn waiting(cx: &App) -> AnyElement {
    let bar =
        |at: usize| motion::waiting(div().my(px(10.)).h(px(24.)).rounded(px(7.)).bg(quiet(cx)), ("tool-waiting", at));
    div().id("tool-waiting").children((0..6).map(bar)).into_any_element()
}
