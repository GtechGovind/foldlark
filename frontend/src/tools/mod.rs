//! Pages that lie over the open folder and do one larger job, and pages that take the place of a folder.

mod changes;
mod checksums;
mod checksums_draw;
#[cfg(test)]
#[path = "../../tests/unit/tools/checksums.rs"]
mod checksums_tests;
mod drives;
mod import;
mod own_commands;
#[cfg(test)]
#[path = "../../tests/unit/tools/own_commands.rs"]
mod own_commands_tests;
pub mod pages;
mod parts;
mod pictures;
#[cfg(test)]
#[path = "../../tests/unit/tools/pictures.rs"]
mod pictures_tests;
mod places;
mod presets;
mod rename;
mod rename_cards;
mod rename_draw;
mod rename_step;
#[cfg(test)]
#[path = "../../tests/unit/tools/rename.rs"]
mod rename_tests;
mod rename_text;
mod rules;
mod rules_draw;
#[cfg(test)]
#[path = "../../tests/unit/tools/rules.rs"]
mod rules_tests;
mod space;
mod space_lists;
mod space_map;
#[cfg(test)]
#[path = "../../tests/unit/tools/split.rs"]
mod split_tests;

use gpui::{
    AnyElement, App, Context, Div, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder, px,
};
use gpui_component::input::Input;

pub use checksums::Checksums;
pub use own_commands::OwnCommands;
pub use pictures::Pictures;
pub use rename::BatchRename;
pub use rules::RulesPage;

use crate::ui::{
    controls::quiet,
    text::t,
    theme::{colors, letters},
    touch,
};

/// An open page.
#[derive(Clone)]
pub enum Tool {
    Rename(Entity<BatchRename>),
    Checksums(Entity<Checksums>),
    Pictures(Entity<Pictures>),
    OwnCommands(Entity<OwnCommands>),
    Rules(Entity<RulesPage>),
}

impl Tool {
    /// Gives the page the keyboard.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Rename(page) => page.update(cx, |page, cx| page.focus(window, cx)),
            Self::Checksums(page) => page.update(cx, |page, cx| page.focus(window, cx)),
            Self::Pictures(page) => page.update(cx, |page, cx| page.focus(window, cx)),
            Self::OwnCommands(page) => page.update(cx, |page, cx| page.focus(window, cx)),
            Self::Rules(page) => page.update(cx, |page, cx| page.focus(window, cx)),
        }
    }

    pub fn draw(&self) -> AnyElement {
        match self {
            Self::Rename(page) => page.clone().into_any_element(),
            Self::Checksums(page) => page.clone().into_any_element(),
            Self::Pictures(page) => page.clone().into_any_element(),
            Self::OwnCommands(page) => page.clone().into_any_element(),
            Self::Rules(page) => page.clone().into_any_element(),
        }
    }
}

/// Runs `work` when Escape is pressed inside `focus`. A text box would keep that key for itself.
fn on_escape<T: 'static>(
    focus: &FocusHandle,
    cx: &mut Context<T>,
    work: fn(&mut T, &mut Window, &mut Context<T>),
) -> Subscription {
    let (page, inside) = (cx.weak_entity(), focus.clone());
    cx.intercept_keystrokes(move |event, window, cx| {
        if event.keystroke.key == "escape" && inside.contains_focused(window, cx) {
            cx.stop_propagation();
            // The page may be closing already.
            let _ = page.update(cx, |page, cx| work(page, window, cx));
        }
    })
}

/// The head of a page: its title, and its buttons at the right.
fn head(title: impl Into<SharedString>, buttons: Vec<AnyElement>, cx: &App) -> Div {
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
                .text_size(letters(24., cx))
                .font_weight(FontWeight(680.))
                .child(title),
        )
        .children(buttons)
}

/// The small title over a part of a page.
fn part_title(title: &'static str, cx: &App) -> Div {
    div().text_size(letters(13., cx)).font_weight(FontWeight(640.)).text_color(colors(cx).muted).child(title)
}

/// The frame around a long list, which shows when the keyboard is in it.
fn list_box(id: &'static str, label: &'static str, count: usize, window: &Window, cx: &App) -> Stateful<Div> {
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
fn row_for(event: &KeyDownEvent, row: usize) -> Option<usize> {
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

fn text_box(input: Input, cx: &App) -> Div {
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
fn labelled(label: &'static str, control: impl IntoElement) -> Div {
    div().flex().flex_none().items_center().gap(px(12.)).child(div().flex_1().child(t(label))).child(control)
}

mod archive;
pub mod properties;
pub mod scan;
pub mod versions;

pub use archive::make_archive;
