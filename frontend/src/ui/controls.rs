//! Small building blocks that several parts of the screen share.

use std::rc::Rc;

use backend_core::actions::ActionId;
use gpui::{
    App, Div, ElementId, FontWeight, InteractiveElement, Rgba, Role, SharedString, Stateful, Styled, Window, div,
    prelude::*, px,
};
use gpui_component::{
    Icon, Sizable,
    button::{Button, ButtonVariants},
};

use super::{
    text::{self, t},
    theme::colors,
    touch,
};

/// A square button with one of our icons. The label is read aloud and shown at the pointer.
pub fn icon_button(id: impl Into<ElementId>, icon: &str, label: impl Into<SharedString>) -> Button {
    let label = label.into();
    Button::new(id)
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
pub fn with_shortcut(label: &str, action: ActionId) -> String {
    match &action.action().shortcut {
        Some(shortcut) => format!("{label} ({})", text::shortcut(shortcut)),
        None => label.into(),
    }
}

/// A button with a word: the main one of a screen in the accent, the others quiet.
pub fn text_button(id: impl Into<ElementId>, label: impl Into<SharedString>, is_main: bool, cx: &App) -> Button {
    let button = Button::new(id)
        .label(label)
        .h(px(touch::target(38.)))
        .px(px(16.))
        .rounded(px(11.))
        .font_weight(FontWeight(600.));
    if is_main { button.primary() } else { button.ghost().bg(quiet(cx)) }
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

/// One of a few values, all in sight.
pub fn choice<T, F, const N: usize>(
    name: &'static str,
    now: T,
    values: [(T, &'static str); N],
    change: F,
    cx: &App,
) -> impl IntoElement + use<T, F, N>
where
    T: Copy + PartialEq + 'static,
    F: Fn(T, &mut Window, &mut App) + Clone + 'static,
{
    let colors = colors(cx);
    div().flex().flex_none().gap(px(2.)).p(px(3.)).rounded(px(11.)).bg(colors.line).children(values.map(
        |(value, label)| {
            let change = change.clone();
            pressable(SharedString::from(format!("{name}-{label}")), format!("{}, {}", t(name), t(label)), cx)
                .debug_selector(move || label.into())
                .aria_selected(value == now)
                .h(px(30.))
                .px(px(13.))
                .rounded(px(8.))
                .cursor_pointer()
                .font_weight(FontWeight(if value == now { 600. } else { 450. }))
                .when(value == now, |button| button.bg(colors.panel))
                .child(t(label))
                .on_click(move |_, window, cx| change(value, window, cx))
        },
    ))
}
