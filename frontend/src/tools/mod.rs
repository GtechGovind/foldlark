//! Pages that lie over the open folder and do one larger job.

mod presets;
mod rename;
mod rename_draw;
mod rename_step;
#[cfg(test)]
#[path = "../../tests/unit/tools/rename.rs"]
mod rename_tests;

use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

pub use rename::BatchRename;

use crate::ui::theme::colors;

/// The head of a page: its title, and its buttons at the right.
fn head(title: impl Into<SharedString>, buttons: Vec<AnyElement>) -> Div {
    let title = title.into();
    div()
        .h(px(68.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .pl(px(24.))
        .pr(px(14.))
        .child(
            div()
                .id("tool-title")
                .role(Role::Heading)
                .aria_label(title.clone())
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(24.))
                .font_weight(FontWeight(680.))
                .child(title),
        )
        .children(buttons)
}

/// The small title over a part of a page.
fn part_title(title: &'static str, cx: &App) -> Div {
    div().text_size(px(13.)).font_weight(FontWeight(640.)).text_color(colors(cx).muted).child(title)
}
