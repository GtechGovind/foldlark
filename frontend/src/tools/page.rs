//! What all pages of the tools have: a head, a message in the middle, and a line at the bottom.

use backend_core::items::ItemPath;
use gpui::{AnyElement, App, Div, FontWeight, Role, SharedString, Stateful, div, prelude::*, px};
use gpui_component::button::Button;

use crate::{
    transfers::parts::{bar, text},
    ui::{icons::icon, text::t_with, theme::colors},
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

/// The names of the two things a page compares.
pub fn both(two: &[ItemPath; 2]) -> String {
    let [left, right] = two.each_ref().map(|path| path.to_string_lossy());
    t_with("tools.compare.between", left).replacen("{}", &right, 1)
}

pub fn file_name(path: &ItemPath) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// Why a page has nothing to show, as a key of the language file.
pub fn reason(code: &str) -> &'static str {
    match code {
        "stopped" => "tools.stopped",
        "not_found" | "missing" => "tools.problem.gone",
        "access_denied" => "tools.problem.closed",
        "drive_gone" => "tools.problem.drive_gone",
        "in_use" => "tools.problem.in_use",
        "not_text" => "tools.problem.not_text",
        "too_large" => "tools.problem.too_large",
        "cloud_unavailable" | "cloud_only" => "tools.problem.cloud",
        "not_a_folder" => "tools.problem.not_a_folder",
        "into_itself" => "tools.problem.inside",
        _ => "tools.problem.unreadable",
    }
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
