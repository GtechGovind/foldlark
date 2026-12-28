//! Draws the open menu and the one beside it.

use gpui::{
    AnyElement, App, Bounds, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseDownEvent, ObjectFit,
    ParentElement, Pixels, Render, Rgba, Role, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement,
    Styled, StyledImage, Window, anchored, deferred, div, img, linear_color_stop, linear_gradient,
    prelude::FluentBuilder, px, relative,
};

use super::{
    layer::MenuLayer,
    open::USUAL,
    place::{LINE, PADDING, TILE, TILE_GAP, height as whole_height, row as row_height},
    rows::{Choice, Menu, Row},
    width::INSIDE,
};
use crate::ui::{
    icons::icon,
    keys,
    text::t,
    theme::{Colors, colors, letters, shadow, sizes},
};

/// One of the two menus on the screen.
#[derive(Clone, Copy)]
struct Part<'a> {
    menu: &'a Menu,
    area: Bounds<Pixels>,
    lit: Option<usize>,
    has_keyboard: bool,
    is_beside: bool,
    scroll: &'a ScrollHandle,
}

/// The library draws its messages at half of the highest number. They would cover the end of an open menu.
const ABOVE_MESSAGES: usize = usize::MAX / 2 + 1;

impl Render for MenuLayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let usual = self.usual_others.unwrap_or(USUAL);
        let Some(open) = &mut self.open else { return div().children(self.naming_box(cx)) };
        let (area, area_beside) = open.areas(usual, window);
        let in_first = open.beside.as_ref().is_none_or(|beside| !beside.has_keyboard);
        let first = Part {
            menu: &open.menu,
            area,
            lit: open.at,
            has_keyboard: in_first,
            is_beside: false,
            scroll: &open.scroll,
        };
        let beside = open.beside.as_ref().zip(open.menu_beside()).zip(area_beside);
        let beside = beside.map(|((beside, menu), area)| Part {
            menu,
            area,
            lit: beside.at,
            has_keyboard: !in_first,
            is_beside: true,
            scroll: &beside.scroll,
        });
        let parts = [Some(first), beside].into_iter().flatten().map(|part| draw(part, cx)).collect::<Vec<_>>();
        div().child(
            deferred(
                div()
                    .track_focus(&open.focus)
                    .on_key_down(cx.listener(Self::key))
                    // A click elsewhere closes the menu and still does its own work.
                    .capture_any_mouse_down(cx.listener(move |layer, event: &MouseDownEvent, window, cx| {
                        let inside = |area: Bounds<Pixels>| area.contains(&event.position);
                        if !inside(area) && !area_beside.is_some_and(inside) {
                            layer.close(window, cx);
                        }
                    }))
                    .children(parts),
            )
            .with_priority(ABOVE_MESSAGES),
        )
    }
}

fn draw(part: Part, cx: &mut Context<MenuLayer>) -> AnyElement {
    let colors = colors(cx);
    let tiles = part.menu.tiles.len();
    let mut children = Vec::new();
    if tiles > 0 {
        let tiles = part.menu.tiles.iter().enumerate().map(|(at, row)| tile(row, at, part, cx));
        children.push(
            div().flex().flex_none().gap(px(6.)).pb(TILE_GAP).h(TILE + TILE_GAP).children(tiles).into_any_element(),
        );
    }
    let mut at = tiles;
    for (number, group) in part.menu.groups.iter().enumerate() {
        if number > 0 {
            let line = div().flex_none().h(px(1.)).mx(px(12.)).my((LINE - px(1.)) / 2.).bg(colors.line);
            children.push(line.into_any_element());
        }
        for row in group {
            children.push(line_of(row, at, part, cx).into_any_element());
            at += 1;
        }
    }
    let (scrolled, height) = (part.scroll.offset().y, part.area.size.height);
    let is_more_above = scrolled < px(-1.);
    let is_more_below = whole_height(part.menu) + scrolled > height + px(1.);
    let rows = div()
        .id(if part.is_beside { "menu-beside" } else { "menu" })
        .role(Role::Menu)
        .aria_label(t("menus.title"))
        .w(part.area.size.width)
        .h(part.area.size.height)
        .p(PADDING)
        .text_color(colors.text)
        .text_size(px(sizes(cx).text))
        .font_weight(FontWeight(500.))
        .overflow_y_scroll()
        .track_scroll(part.scroll)
        .flex()
        .flex_col()
        .children(children);
    anchored()
        .position(part.area.origin)
        .child(
            div()
                .relative()
                .rounded(px(16.))
                .bg(colors.panel)
                .shadow(shadow(true, cx))
                .occlude()
                .child(rows)
                .when(is_more_above, |menu| menu.child(goes_on(true, cx)))
                .when(is_more_below, |menu| menu.child(goes_on(false, cx))),
        )
        .into_any_element()
}

/// The sign at an edge of a menu that can be scrolled further. A click on it reaches the row behind.
fn goes_on(is_up: bool, cx: &App) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let (sign, turn) = if is_up { ("chevron-up", 0.) } else { ("chevron-down", 180.) };
    let edge =
        linear_gradient(turn, linear_color_stop(colors.panel.opacity(0.), 0.), linear_color_stop(colors.panel, 0.6));
    div()
        .debug_selector(|| sign.into())
        .absolute()
        .left_0()
        .w_full()
        .h(px(34.))
        .flex()
        .justify_center()
        .rounded(px(16.))
        .bg(edge)
        .map(|sign| if is_up { sign.top_0().items_start() } else { sign.bottom_0().items_end() })
        .child(icon(sign, px(17.)).text_color(colors.muted))
}

/// What tiles and rows have in common: light, pointer, click and the words for a screen reader.
fn part_of(row: &Row, at: usize, part: Part, cx: &mut Context<MenuLayer>) -> Stateful<Div> {
    let is_lit = part.lit == Some(at);
    let (is_beside, is_free) = (part.is_beside, row.blocked.is_none());
    let is_open = if is_beside { part.menu.is_unfolded(at) } else { is_lit && !part.has_keyboard };
    let label = row.label;
    div()
        .id((if is_beside { "beside" } else { "row" }, at))
        .debug_selector(|| label.into())
        .role(if row.checked.is_some() { Role::MenuItemCheckBox } else { Role::MenuItem })
        .aria_label(spoken(row, cx))
        .aria_position_in_set(at + 1)
        .aria_size_of_set(part.menu.all().count())
        .when_some(row.checked, |this, is_on| this.aria_toggled(is_on.into()))
        .when(row.sub.is_some(), |this| this.aria_expanded(is_open))
        .when(is_lit && part.has_keyboard, |this| this.aria_active_descendant())
        .flex()
        .flex_none()
        .items_center()
        .text_color(text_color(row, &colors(cx)))
        .when(is_lit, |this| this.bg(colors(cx).selected))
        .when(is_free, |this| {
            this.cursor_pointer()
                .on_hover(cx.listener(move |layer, is_over: &bool, window, cx| match (is_over, is_beside) {
                    (true, true) => layer.point_beside(at, cx),
                    (true, false) => layer.point(at, window, cx),
                    (false, _) => {}
                }))
                .on_click(cx.listener(move |layer, _, window, cx| layer.choose(is_beside, at, window, cx)))
        })
}

fn tile(row: &Row, at: usize, part: Part, cx: &mut Context<MenuLayer>) -> impl IntoElement + use<> {
    let quiet = colors(cx).behind[1];
    part_of(row, at, part, cx)
        .flex_1()
        .min_w_0()
        .h(TILE)
        .flex_col()
        .justify_center()
        .gap(px(5.))
        .rounded(px(11.))
        .when(part.lit != Some(at), |tile| tile.bg(quiet))
        .children(row.icon.map(|name| icon(name, px(20.)).text_color(text_color(row, &colors(cx)))))
        .child(div().text_size(letters(12., cx)).line_height(relative(1.2)).truncate().child(name(row)))
}

fn line_of(row: &Row, at: usize, part: Part, cx: &mut Context<MenuLayer>) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let has_icons = part.menu.all().any(|row| row.icon.is_some() || row.picture.is_some());
    let hint = hint(row, cx);
    let arrow = if part.is_beside && part.menu.is_unfolded(at) { "chevron-down" } else { "chevron-right" };
    part_of(row, at, part, cx)
        .h(row_height())
        .gap(px(13.))
        .px(px(12.))
        .pl(px(12.) + INSIDE * f32::from(row.inside))
        .rounded(px(10.))
        .child(mark(row, has_icons, &colors, cx))
        // A long app name is cut short instead of making the menu wider.
        .child(div().flex_1().min_w_0().truncate().child(name(row)))
        .children(hint.map(|hint| div().flex_none().text_size(letters(12.5, cx)).text_color(colors.muted).child(hint)))
        .when(row.checked == Some(true), |line| line.child(icon("check", px(17.)).text_color(colors.accent_text)))
        .when(row.sub.is_some(), |line| line.child(icon(arrow, px(17.)).text_color(colors.muted)))
}

/// The icon before the text, or the first letter of an app.
fn mark(row: &Row, has_icons: bool, colors: &Colors, cx: &App) -> AnyElement {
    if let Some(picture) = &row.picture {
        return img(picture.clone()).size(px(19.)).flex_none().object_fit(ObjectFit::ScaleDown).into_any_element();
    }
    if matches!(row.choice, Choice::OpenWith(..)) {
        let letter = name(row).chars().next().map(|letter| letter.to_uppercase().to_string());
        return div()
            .size(px(20.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .bg(colors.accent)
            .text_color(colors.on_accent)
            .text_size(letters(11., cx))
            .font_weight(FontWeight(650.))
            .children(letter)
            .into_any_element();
    }
    match row.icon {
        Some(name) => icon(name, px(19.)).text_color(row.color.unwrap_or(text_color(row, colors))).into_any_element(),
        // Lines up with the texts below and above.
        None if has_icons => div().w(px(19.)).flex_none().into_any_element(),
        None => div().into_any_element(),
    }
}

fn text_color(row: &Row, colors: &Colors) -> Rgba {
    match (row.blocked, row.danger) {
        (Some(_), _) => colors.muted,
        (None, true) => colors.danger,
        (None, false) => colors.text,
    }
}

pub fn name(row: &Row) -> SharedString {
    row.name.clone().unwrap_or_else(|| t(row.label).into())
}

/// The keys at the right, or why the row cannot be chosen.
pub fn hint(row: &Row, cx: &App) -> Option<SharedString> {
    match (row.blocked, row.shortcut) {
        (Some(""), _) | (None, None) => None,
        (Some(reason), _) => Some(t(reason).into()),
        (None, Some(action)) => keys::text_of(action, cx).map(SharedString::from),
    }
}

fn spoken(row: &Row, cx: &App) -> SharedString {
    match hint(row, cx) {
        Some(hint) => format!("{}, {hint}", name(row)).into(),
        None => name(row),
    }
}
