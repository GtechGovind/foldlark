//! The controls of the settings. Each has a name for screen readers and works with the keyboard.

use std::{cell::Cell, rc::Rc};

use backend_core::{
    actions::Keys,
    settings::{Accent, Settings},
};
use gpui::{
    App, Context, Div, FontWeight, InteractiveElement, ParentElement, Pixels, Point, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{ElementExt, slider::Slider};

use super::{
    SettingsView,
    options::{Pick, Range},
};
use crate::{
    menus::{self, Choice, Menu, Row},
    ui::{
        controls::{pressable, quiet},
        icons::icon,
        text::{press_parts, t},
        theme::{ON_STRONG_ACCENT, accent_color, colors, letters},
        touch,
    },
};

pub const ACCENTS: [(Accent, &str); 6] = [
    (Accent::Blue, "settings.accent.blue"),
    (Accent::Teal, "settings.accent.teal"),
    (Accent::Green, "settings.accent.green"),
    (Accent::Orange, "settings.accent.orange"),
    (Accent::Red, "settings.accent.red"),
    (Accent::Purple, "settings.accent.purple"),
];

/// Pressing it gives the other value to `change`.
pub fn switch(
    label: impl Into<SharedString>,
    is_on: bool,
    change: impl Fn(bool, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let (colors, label) = (colors(cx), label.into());
    let change = Rc::new(change);
    let near = change.clone();
    let room = SharedString::from(format!("{label}-room"));
    let switch = pressable(label.clone(), label.clone(), cx)
        .debug_selector(|| format!("switch-{label}"))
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
    touch::roomy(room, switch, move |window, cx| near(!is_on, window, cx))
}

/// Something from a short list that is all in sight.
pub fn segments<T: Copy + PartialEq + 'static>(
    label: &'static str,
    now: Option<T>,
    values: impl IntoIterator<Item = (T, &'static str)>,
    choose: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Div {
    let colors = colors(cx);
    let segment = |(value, name): (T, &'static str)| {
        let (is_chosen, choose) = (now == Some(value), choose.clone());
        pressable(SharedString::from(format!("{label}-{name}")), format!("{}, {}", t(label), t(name)), cx)
            .debug_selector(|| format!("{label}-{name}"))
            .role(Role::RadioButton)
            .aria_toggled(is_chosen.into())
            .min_h(px(32.))
            .max_w_full()
            .px(px(16.))
            .rounded(px(9.))
            .cursor_pointer()
            .font_weight(FontWeight(if is_chosen { 640. } else { 480. }))
            .when(is_chosen, |segment| segment.bg(colors.panel))
            .child(t(name))
            .on_click(move |_, window, cx| choose(value, window, cx))
    };
    let frame = gpui::Rgba { a: 1., ..colors.frame };
    // Long words of a language go to a second line.
    let segments = div().flex().flex_wrap().min_w_0().max_w_full().p(px(3.)).rounded(px(12.)).bg(frame);
    segments.children(values.into_iter().map(segment))
}

/// The chosen value, which opens a menu with the others.
pub fn list(
    label: &'static str,
    picks: &'static [Pick],
    now: &Settings,
    cx: &mut Context<SettingsView>,
) -> Stateful<Div> {
    let chosen = picks.iter().find(|pick| (pick.is_chosen)(now)).map_or("", |pick| t(pick.label));
    let (button, below) = drop_button(label, chosen, cx);
    button.on_click(cx.listener(move |view, _, window, cx| {
        let row = |pick: &'static Pick| {
            let page = cx.weak_entity();
            let work = move |_: &mut Window, cx: &mut App| {
                // The page may be closed by now.
                let _ = page.update(cx, |view, cx| view.change(pick.choose, cx));
            };
            Row { icon: None, ..Row::new("", pick.label, Choice::Do(Rc::new(work))) }
                .checked((pick.is_chosen)(&view.now))
        };
        let menu = Menu::new(vec![picks.iter().map(row).collect()]);
        menus::open(menu, below.get(), view.run.clone(), window, cx);
    }))
}

/// A button that shows the chosen value, and where the menu of the others opens, known once it is drawn.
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
        .on_prepaint(move |bounds, _, _| drawn.set(bounds.bottom_left() + gpui::point(px(0.), px(4.))));
    (button, below)
}

pub fn slider(view: &SettingsView, label: &'static str, range: &'static Range, cx: &App) -> Div {
    let accent = colors(cx).accent;
    let slider = view.sliders.get(label).map(|(slider, _)| {
        touch::draggable(Slider::new(slider).accessibility_label(t(label)).bg(accent).text_color(accent))
    });
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(12.))
        .flex_1()
        .min_w(px(150.))
        .child(
            div()
                .debug_selector(|| format!("slider-{label}"))
                .flex_1()
                .max_w(px(210.))
                .h(px(touch::target(24.)))
                .children(slider),
        )
        .child(
            div()
                .w(px(62.))
                .flex_none()
                .text_right()
                .whitespace_nowrap()
                .font_weight(FontWeight(560.))
                .child(range.say((range.read)(&view.now))),
        )
}

/// The accents in their strong colours, whatever the theme is.
pub fn dots(now: Accent, cx: &mut Context<SettingsView>) -> Div {
    div().flex().flex_none().gap(px(9.)).children(ACCENTS.map(|(accent, name)| {
        pressable(name, format!("{}, {}", t("settings.accent"), t(name)), cx)
            .debug_selector(|| name.into())
            .role(Role::RadioButton)
            .aria_toggled((accent == now).into())
            .size(px(30.))
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .bg(accent_color(accent, false))
            .when(accent == now, |dot| dot.child(icon("check", px(16.)).text_color(gpui::rgb(ON_STRONG_ACCENT))))
            .on_click(cx.listener(move |view, _, _, cx| view.change(move |new| new.accent = accent, cx)))
    }))
}

/// A quiet button with a word and maybe an icon. Give it `on_click`.
pub fn button(
    name: Option<&'static str>,
    label: &'static str,
    spoken: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    box_button(label, spoken, cx)
        .h(px(38.))
        .px(px(16.))
        .gap(px(9.))
        .font_weight(FontWeight(620.))
        .children(name.map(|name| icon(name, px(18.)).text_color(colors(cx).text)))
        .child(t(label))
}

fn box_button(label: &'static str, spoken: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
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

/// One cap for each key of a shortcut, and some room between two presses.
pub fn caps(keys: &Keys, cx: &App) -> Div {
    let presses = keys.presses().map(|press| key_caps(press_parts(press), cx));
    div().flex().flex_none().gap(px(14.)).children(presses)
}

pub fn key_caps(names: impl IntoIterator<Item = String>, cx: &App) -> Div {
    let cap = |name: String| {
        div()
            .min_w(px(26.))
            .px(px(8.))
            .py(px(2.))
            .flex()
            .justify_center()
            .rounded(px(7.))
            .bg(quiet(cx))
            .text_size(letters(12.5, cx))
            .font_weight(FontWeight(560.))
            .child(name)
    };
    div().flex().flex_none().gap(px(5.)).children(names.into_iter().map(cap))
}
