//! What the pages of the tools share: the head, a message in the middle, a line at the bottom, and their controls.

use backend_core::{items::ItemPath, navigation::Tool};
use gpui::{AnyElement, App, Div, FontWeight, KeyDownEvent, Role, SharedString, Stateful, Window, div, prelude::*, px};
use gpui_component::{button::Button, input::Input};

use crate::{
    transfers::parts::{bar, text},
    ui::{
        controls::quiet,
        icons::icon,
        motion,
        text::{t, t_with},
        theme::{colors, letters, sizes},
        touch,
    },
};

/// The room at both sides.
pub const SIDE: f32 = 24.;
/// The least room for the name of a page in a pane.
const NARROWEST: f32 = 180.;

/// The name of the page and what it is about, with its buttons at the right. A page in a pane says what it is about, and
/// its buttons go below the name when the pane is narrow. A page over the whole window has room for one line.
pub fn head(title: impl Into<SharedString>, about: Option<SharedString>, buttons: Vec<AnyElement>, cx: &App) -> Div {
    let narrowest = if about.is_some() { NARROWEST } else { 0. };
    head_with(title.into(), about, buttons, narrowest, cx)
}

/// With a `narrowest` name, the buttons go below it when both do not fit.
fn head_with(
    title: SharedString,
    about: Option<SharedString>,
    buttons: Vec<AnyElement>,
    narrowest: f32,
    cx: &App,
) -> Div {
    div()
        .flex_none()
        .min_h(px(68.))
        .flex()
        .when(narrowest > 0., |head| head.flex_wrap())
        .items_center()
        .gap(px(8.))
        .px(px(SIDE))
        .py(px(12.))
        .child(
            div()
                .flex_1()
                .min_w(px(narrowest))
                .child(
                    div()
                        .id("tool-title")
                        .role(Role::Heading)
                        .aria_label(title.clone())
                        .truncate()
                        .text_size(px(sizes(cx).text + 10.))
                        .font_weight(FontWeight(680.))
                        .child(title),
                )
                .children(about.map(|about| text("tool-about", about).truncate().text_color(colors(cx).muted))),
        )
        .children(buttons)
}

/// A page in a pane that is about no folder: its name, `buttons` at the right of it, and room for what it shows.
pub fn page(tool: &Tool, buttons: Vec<AnyElement>, cx: &App) -> Stateful<Div> {
    let title = t(super::pages::title(tool));
    div()
        .id(super::pages::title(tool))
        .role(Role::Group)
        .aria_label(title)
        .size_full()
        .flex()
        .flex_col()
        .pl(px(SIDE))
        .pr(px(14.))
        .text_color(colors(cx).text)
        .text_size(px(sizes(cx).text))
        .child(head_with(title.into(), None, buttons, NARROWEST, cx).px_0())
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
pub fn note(says: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    text("tool-note", says).role(Role::Status).flex_none().py(px(10.)).text_color(colors(cx).muted)
}

/// Grey bars where rows will be.
pub fn waiting(cx: &App) -> AnyElement {
    let bar =
        |at: usize| motion::waiting(div().my(px(10.)).h(px(24.)).rounded(px(7.)).bg(quiet(cx)), ("tool-waiting", at));
    div().id("tool-waiting").children((0..6).map(bar)).into_any_element()
}

/// The names of the two things a page compares. The same name twice says nothing, so then it is where they are.
pub fn both(two: &[ItemPath; 2]) -> String {
    let [mut left, mut right] = two.each_ref().map(file_name);
    if left == right {
        [left, right] = two.each_ref().map(|path| path.to_string_lossy().into_owned());
    }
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
        .child(
            div().max_w(px(340.)).text_center().text_size(letters(16., cx)).font_weight(FontWeight(640.)).child(says),
        )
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
        .child(div().text_size(letters(16., cx)).font_weight(FontWeight(640.)).child(says))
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

/// The small title over a part of a page.
pub fn part_title(title: &'static str, cx: &App) -> Div {
    div().text_size(letters(13., cx)).font_weight(FontWeight(640.)).text_color(colors(cx).muted).child(title)
}

/// The frame around a long list, which shows when the keyboard is in it.
pub fn list_box(id: &'static str, label: &'static str, count: usize, window: &Window, cx: &App) -> Stateful<Div> {
    let focused = colors(cx).accent_text;
    div()
        .id(id)
        .debug_selector(|| id.into())
        .role(Role::List)
        .aria_label(label)
        .aria_size_of_set(count)
        .tab_index(0)
        .flex_1()
        .min_h_0()
        .relative()
        .rounded(px(11.))
        .border_2()
        .border_color(gpui::transparent_black())
        .when(window.last_input_was_keyboard(), |list| list.focus(move |style| style.border_color(focused)))
}

/// The row a key leads to from `row`. It may lie behind the last one.
pub fn row_for(event: &KeyDownEvent, row: usize) -> Option<usize> {
    const PAGE: usize = 10;
    if event.keystroke.modifiers.modified() {
        return None;
    }
    match event.keystroke.key.as_str() {
        "down" => Some(row + 1),
        "up" => Some(row.saturating_sub(1)),
        "pagedown" => Some(row + PAGE),
        "pageup" => Some(row.saturating_sub(PAGE)),
        "home" => Some(0),
        "end" => Some(usize::MAX),
        _ => None,
    }
}

/// The frame around a box to type in.
pub fn text_box(input: Input, cx: &App) -> Div {
    div()
        .flex_1()
        .h(px(touch::target(36.)))
        .flex()
        .items_center()
        .px(px(12.))
        .rounded(px(11.))
        .bg(quiet(cx))
        .child(input.appearance(false).px_0())
}

/// Something with its name at the left.
pub fn labelled(label: &'static str, control: impl IntoElement) -> Div {
    div().flex().flex_none().items_center().gap(px(12.)).child(div().flex_1().child(t(label))).child(control)
}
