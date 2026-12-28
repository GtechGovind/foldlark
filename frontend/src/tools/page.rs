//! What the pages of the tools share: the head, a message in the middle, a line at the bottom, and their controls.

use std::rc::Rc;

use backend_core::{actions::ActionId, items::ItemPath, navigation::Tool};
use gpui::{
    AnyElement, App, Div, FontWeight, KeyDownEvent, Pixels, Role, SharedString, Stateful, Window, div, prelude::*, px,
};
use gpui_component::{button::Button, tooltip::Tooltip};

use super::rows::line_height;
use crate::{
    app::{Command, Run},
    menus::{self, Choice, Menu, Row},
    transfers::parts::{bar, text},
    ui::{
        controls::{choice_of, component_icon, drop_button, quiet, text_button},
        icons::icon,
        motion,
        text::{t, t_with},
        theme::{colors, letters, sizes},
    },
};

/// The room at both sides of a page that is alone on its sheet.
const SIDE: f32 = 24.;
/// The room inside a line and inside the bar over a pane. In a split view a page has no more.
pub const INSIDE: f32 = 14.;

/// The room at both sides of what a page in a pane shows.
pub fn side(is_alone: bool) -> Pixels {
    px(if is_alone { SIDE } else { INSIDE })
}

/// The room at both sides of lines, which have [`INSIDE`] themselves.
pub fn beside_lines(is_alone: bool) -> Pixels {
    side(is_alone) - px(INSIDE)
}

/// The name of a page over the whole sheet, with its buttons at the right.
pub fn head(title: impl Into<SharedString>, buttons: Vec<AnyElement>, cx: &App) -> Div {
    let name = div().flex_1().min_w_0().child(heading(title.into(), cx));
    line(px(SIDE)).min_h(px(68.)).py(px(12.)).child(name).children(buttons)
}

/// The head of a page in a pane: its name, what it is about below it, and its buttons at the right. In a split view the
/// bar over the pane carries the name. When the pane is narrow, the buttons go below, all together.
pub fn pane_head(
    is_alone: bool,
    title: &'static str,
    about: Option<SharedString>,
    buttons: Vec<AnyElement>,
    cx: &App,
) -> Div {
    let (least, up, down) = if is_alone { (180., 12., 12.) } else { (120., 8., 8.) };
    let has_words = is_alone || about.is_some();
    let words = div()
        .flex_1()
        .min_w(px(least))
        .when(is_alone, |words| words.child(heading(title.into(), cx)))
        .children(about.map(|about| text("tool-about", about).truncate().text_color(colors(cx).muted)));
    line(side(is_alone))
        .when(is_alone, |head| head.min_h(px(68.)))
        .flex_wrap()
        .pt(px(up))
        .pb(px(down))
        .children(has_words.then_some(words))
        .child(together(8.).children(buttons))
}

/// Buttons that go to the next line all together.
fn together(gap: f32) -> Div {
    div().flex().flex_wrap().items_center().gap(px(gap)).max_w_full()
}

fn line(side: Pixels) -> Div {
    div().flex_none().flex().items_center().gap(px(8.)).px(side)
}

pub fn heading(title: SharedString, cx: &App) -> Stateful<Div> {
    div()
        .id("tool-title")
        .debug_selector(|| "tool-title".into())
        .role(Role::Heading)
        .aria_label(title.clone())
        .truncate()
        .text_size(px(sizes(cx).text + 10.))
        .font_weight(FontWeight(680.))
        .child(title)
}

/// A page in a pane that is about no folder: its name, `buttons` at the right of it, and room for what it shows, which
/// has [`INSIDE`] at its sides itself.
pub fn page(tool: &Tool, is_alone: bool, buttons: Vec<AnyElement>, cx: &App) -> Stateful<Div> {
    let title = t(super::pages::title(tool));
    let has_head = is_alone || !buttons.is_empty();
    div()
        .id(super::pages::title(tool))
        .role(Role::Group)
        .aria_label(title)
        .size_full()
        .flex()
        .flex_col()
        // A low pane has no room for all of it.
        .overflow_y_scroll()
        .px(beside_lines(is_alone))
        .text_color(colors(cx).text)
        .text_size(px(sizes(cx).text))
        .when(has_head, |page| page.child(pane_head(is_alone, title, None, buttons, cx).px(px(INSIDE))))
}

/// A page in a pane with a long list. In a low pane the list keeps a few lines and the head scrolls away, while the
/// buttons at the foot stay.
pub fn sheet(head: impl IntoElement, body: impl IntoElement, foot: Option<AnyElement>, cx: &App) -> Stateful<Div> {
    let least = line_height(cx) * 2.;
    let upper = div().id("tool-sheet-upper").flex_1().min_h(least).flex().flex_col().overflow_y_scroll();
    let all = div().id("tool-sheet").size_full().flex().flex_col().overflow_y_scroll().text_color(colors(cx).text);
    all.child(upper.child(head).child(body)).children(foot)
}

/// One of a few values for a page in a pane. In a split view, where there is little room, a button shows the chosen one
/// and opens the others. Each value has a key and a text.
pub fn pick<T: Copy + PartialEq + 'static>(
    is_alone: bool,
    name: &'static str,
    now: T,
    values: Vec<(T, &'static str, SharedString)>,
    change: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
    run: &Run,
    cx: &App,
) -> AnyElement {
    if is_alone {
        return choice_of(name, now, values, change, cx).into_any_element();
    }
    let chosen =
        values.iter().find(|(value, ..)| *value == now).map_or(SharedString::default(), |(.., text)| text.clone());
    let (button, below) = drop_button(name, chosen, cx);
    let run = run.clone();
    button
        .tooltip(move |window, cx| Tooltip::new(t(name)).build(window, cx))
        .on_click(move |_, window, cx| {
            let row = |(value, label, text): &(T, &'static str, SharedString)| {
                let (value, change) = (*value, change.clone());
                let work = move |window: &mut Window, cx: &mut App| change(value, window, cx);
                Row { icon: None, name: Some(text.clone()), ..Row::new("", label, Choice::Do(Rc::new(work))) }
                    .checked(value == now)
            };
            let menu = Menu::new(vec![values.iter().map(row).collect()]);
            menus::open(menu, below.get(), run.clone(), window, cx);
        })
        .into_any_element()
}

/// The values of [`pick`] with the words of the language.
pub fn worded<T: Copy>(values: &[(T, &'static str)]) -> Vec<(T, &'static str, SharedString)> {
    values.iter().map(|(value, label)| (*value, *label, t(label).into())).collect()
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
    text("tool-note", says).role(Role::Status).flex_none().px(px(INSIDE)).py(px(10.)).text_color(colors(cx).muted)
}

/// What is being looked for, and grey bars where it will be.
pub fn waiting(says: &'static str, cx: &App) -> AnyElement {
    let bar = |at: usize| {
        motion::waiting(div().mx(px(INSIDE)).my(px(10.)).h(px(24.)).rounded(px(7.)).bg(quiet(cx)), ("tool-waiting", at))
    };
    div().id("tool-waiting").child(note(t(says), cx)).children((0..6).map(bar)).into_any_element()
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
            div().max_w(px(380.)).text_center().text_size(letters(16., cx)).font_weight(FontWeight(640.)).child(says),
        )
        .when(!buttons.is_empty(), |message| {
            message.child(div().flex().flex_wrap().justify_center().gap(px(10.)).mt(px(8.)).children(buttons))
        })
}

/// What a page needs is switched off, and this leads to the switch.
pub fn to_settings(run: &Run, cx: &App) -> Button {
    let run = run.clone();
    text_button("tool-settings", t("tools.open_settings"), false, cx)
        .debug_selector(|| "tool-settings".into())
        .icon(component_icon("gear"))
        .on_click(move |_, window, cx| run(Command::Action(ActionId::OpenSettings), window, cx))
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
pub fn foot(is_alone: bool, says: impl Into<SharedString>, buttons: Vec<Button>) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .px(side(is_alone))
        .py(px(12.))
        .child(text("tool-sum", says).role(Role::Status).flex_1().min_w(px(110.)))
        .children((!buttons.is_empty()).then(|| together(12.).children(buttons)))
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

/// Something with its name at the left.
pub fn labelled(label: &'static str, control: impl IntoElement) -> Div {
    div().flex().flex_none().items_center().gap(px(12.)).child(div().flex_1().child(t(label))).child(control)
}
