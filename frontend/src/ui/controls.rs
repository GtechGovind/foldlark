//! Small building blocks that several parts of the screen share.

use std::{cell::Cell, rc::Rc};

use backend_core::actions::ActionId;
use gpui::{
    App, Div, ElementId, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement, Pixels, Point, Rgba, Role,
    SharedString, Stateful, Styled, TextRun, Window, div, prelude::*, px,
};
use gpui_component::{
    ElementExt, Icon, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    input::{Input, InputState},
};

use super::{
    icons::icon,
    keys,
    text::t,
    theme::{colors, letters, low_shadow},
    touch,
};
use crate::menus;

/// Tests find it by its id.
fn named_button(id: impl Into<ElementId>) -> Button {
    let id = id.into();
    Button::new(id.clone()).debug_selector(|| id.to_string())
}

/// A square button with one of our icons. The label is read aloud and shown at the pointer.
pub fn icon_button(id: impl Into<ElementId>, icon: &str, label: impl Into<SharedString>) -> Button {
    let label = label.into();
    named_button(id)
        .ghost()
        // The icon takes three quarters of this.
        .with_size(px(26.7))
        .icon(component_icon(icon))
        .size(px(38.))
        .min_w(px(touch::target(0.)))
        .min_h(px(touch::target(0.)))
        .rounded(px(10.))
        .accessibility_label(label.clone())
        .tooltip(label)
}

/// One of our icons for a button or menu of the component library.
pub fn component_icon(name: &str) -> Icon {
    Icon::empty().path(format!("icons/{name}.svg"))
}

/// An empty box that works like a button, for content a normal button has no room for.
/// Give it `on_click`. Enter and Space then press it too.
pub fn pressable(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let focused = colors(cx).accent_text;
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .flex()
        .items_center()
        .min_w(px(touch::target(0.)))
        .min_h(px(touch::target(0.)))
        // Always there, so that nothing moves when it gets its colour.
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(move |style| style.border_color(focused))
}

/// A text with the shortcut of its action behind it, such as "Back (Alt Left)".
pub fn with_shortcut(label: &str, action: ActionId, cx: &App) -> String {
    match keys::text_of(action, cx) {
        Some(keys) => format!("{label} ({keys})"),
        None => label.into(),
    }
}

/// A button with a word: the main one of a screen in the accent, the others quiet.
pub fn text_button(id: impl Into<ElementId>, label: impl Into<SharedString>, is_main: bool, cx: &App) -> Button {
    let button = named_button(id)
        .label(label)
        .h(px(touch::target(38.)))
        .px(px(16.))
        .rounded(px(11.))
        .font_weight(FontWeight(600.));
    if is_main { button.primary() } else { button.ghost().bg(quiet(cx)) }
}

/// A [`text_button`] that only closes the dialog it is in.
pub fn close_button(id: impl Into<ElementId>, label: impl Into<SharedString>, is_main: bool, cx: &App) -> Button {
    text_button(id, label, is_main, cx).on_click(|_, window, cx| window.close_dialog(cx))
}

/// Behind quiet buttons and boxes that lie on a sheet.
pub fn quiet(cx: &App) -> Rgba {
    let colors = colors(cx);
    if colors.dark { colors.raised } else { colors.behind[1] }
}

/// Whether something is on. Pressing it, or with a finger near it, gives the other value to `change`.
pub fn switch<F: Fn(bool, &mut Window, &mut App) + 'static>(
    name: &'static str,
    is_on: bool,
    change: F,
    cx: &App,
) -> impl IntoElement + use<F> {
    let colors = colors(cx);
    let change = Rc::new(change);
    let near = change.clone();
    let switch = pressable(name, t(name), cx)
        .role(Role::Switch)
        .aria_toggled(is_on.into())
        .w(px(46.))
        .h(px(26.))
        .min_h_0()
        .flex_none()
        .px(px(3.))
        .rounded_full()
        .cursor_pointer()
        .when(is_on, |switch| switch.justify_end())
        .bg(match (is_on, colors.dark) {
            (true, _) => colors.accent,
            (false, true) => colors.raised,
            (false, false) => colors.line,
        })
        .child(div().size(px(18.)).rounded_full().bg(if is_on { colors.on_accent } else { colors.muted }))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            change(!is_on, window, cx);
        });
    touch::roomy(format!("{name}-room").into(), switch, move |window, cx| near(!is_on, window, cx))
}

/// How bold the chosen one of a few values is.
const CHOSEN: f32 = 640.;
/// Beside the word of a value, and around all of them.
const SEGMENT: f32 = 16.;
const TRACK: f32 = 3.;

/// One of a few values, all in sight.
pub fn choice<T: Copy + PartialEq + 'static>(
    name: &'static str,
    now: impl Into<Option<T>>,
    values: impl IntoIterator<Item = (T, &'static str)>,
    change: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Segments {
    choice_of(name, now, values.into_iter().map(|(value, label)| (value, label, t(label).into())), change, cx)
}

/// Like [`choice`], with a text of its own for each value.
pub fn choice_of<T: Copy + PartialEq + 'static>(
    name: &'static str,
    now: impl Into<Option<T>>,
    values: impl IntoIterator<Item = (T, &'static str, SharedString)>,
    change: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Segments {
    let (colors, now) = (colors(cx), now.into());
    let one = |(value, label, text): (T, &'static str, SharedString)| {
        let (is_chosen, change) = (now == Some(value), change.clone());
        let segment = pressable(SharedString::from(format!("{name}-{label}")), format!("{}, {text}", t(name)), cx)
            .debug_selector(|| format!("{name}-{label}"))
            .role(Role::RadioButton)
            .aria_toggled(is_chosen.into())
            .min_h(px(touch::target(32.)))
            .justify_center()
            .px(px(SEGMENT))
            .rounded(px(9.))
            .cursor_pointer()
            .font_weight(FontWeight(if is_chosen { CHOSEN } else { 480. }))
            .when(is_chosen, |one| one.bg(colors.panel).shadow(low_shadow(cx)))
            .child(text.clone())
            .on_click(move |_, window, cx| change(value, window, cx));
        (segment, text)
    };
    Segments { name, all: values.into_iter().map(one).collect() }
}

/// The values of a [`choice`] side by side, or all below each other where they have no room for that.
#[derive(IntoElement)]
pub struct Segments {
    name: &'static str,
    all: Vec<(Stateful<Div>, SharedString)>,
}

impl RenderOnce for Segments {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_stacked = window.use_keyed_state(self.name, cx, |_, _| false);
        let stacked = *is_stacked.read(cx);
        // All are as wide as in bold, so nothing moves when another one is chosen.
        let style = window.text_style();
        let (mut font, size) = (style.font(), style.font_size.to_pixels(window.rem_size()));
        font.weight = FontWeight(CHOSEN);
        let width = |text: &SharedString| {
            let run = TextRun { len: text.len(), font: font.clone(), ..TextRun::default() };
            let line = window.text_system().shape_line(text.clone(), size, &[run], None);
            (line.width + px(SEGMENT * 2. + 1.)).ceil()
        };
        let widths: Vec<_> = self.all.iter().map(|(_, text)| width(text)).collect();
        let needed = widths.iter().fold(px(TRACK * 2.), |sum, width| sum + *width);
        let segments = self.all.into_iter().zip(widths);
        div()
            .on_prepaint(move |bounds, window, cx| {
                let has_no_room = bounds.size.width < needed - px(1.);
                if *is_stacked.read(cx) != has_no_room {
                    window.on_next_frame(move |_, cx| {
                        is_stacked.update(cx, |is_stacked, cx| {
                            *is_stacked = has_no_room;
                            cx.notify();
                        });
                    });
                }
            })
            .flex()
            .when(stacked, |all| all.flex_col())
            .w(needed)
            .max_w_full()
            .p(px(TRACK))
            .rounded(px(12.))
            .bg(Rgba { a: 1., ..colors(cx).frame })
            .children(segments.map(|((segment, _), width)| if stacked { segment } else { segment.w(width) }))
    }
}

/// A button that shows the chosen value, and where the menu of the others opens, known once it is drawn. The menu ends
/// where the button ends, so that it stays on its page.
pub fn drop_button(
    label: &'static str,
    chosen: impl Into<SharedString>,
    cx: &App,
) -> (Stateful<Div>, Rc<Cell<Point<Pixels>>>) {
    let chosen = chosen.into();
    let below = Rc::new(Cell::new(Point::default()));
    let drawn = below.clone();
    let button = box_button(label, format!("{}, {chosen}", t(label)), cx)
        .h(px(36.))
        .pl(px(14.))
        .pr(px(12.))
        .gap(px(10.))
        .font_weight(FontWeight(560.))
        .child(div().max_w(px(240.)).truncate().child(chosen))
        .child(icon("chevron-down", px(16.)).text_color(colors(cx).text))
        .on_prepaint(move |bounds, _, _| {
            let left = bounds.left().min(bounds.right() - menus::WIDTH);
            drawn.set(gpui::point(left, bounds.bottom() + px(4.)));
        });
    (button, below)
}

/// A box to type in, with a frame while the keyboard is in it.
#[derive(IntoElement)]
pub struct Field {
    focus: FocusHandle,
    input: Input,
}

pub fn field(state: &Entity<InputState>, input: Input, cx: &App) -> Field {
    Field { focus: state.read(cx).focus_handle(cx), input }
}

impl RenderOnce for Field {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let line =
            if self.focus.is_focused(window) { colors(cx).accent_text } else { gpui::transparent_black().into() };
        div()
            .flex_1()
            .min_w_0()
            .h(px(touch::target(letters(38., cx).into())))
            .flex()
            .items_center()
            .px(px(10.))
            .rounded(px(11.))
            .border_2()
            .border_color(line)
            .bg(quiet(cx))
            .child(self.input.appearance(false).px_0())
    }
}

/// A quiet box that works like a button, with room for more than a word.
pub fn box_button(label: &'static str, spoken: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let raised = colors(cx).selected;
    let spoken = spoken.into();
    pressable(SharedString::from(format!("{label}-{spoken}")), spoken, cx)
        .debug_selector(|| label.into())
        .flex_none()
        .rounded(px(11.))
        .bg(quiet(cx))
        .hover(move |style| style.bg(raised))
        .whitespace_nowrap()
        .cursor_pointer()
}
