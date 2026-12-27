//! Draws one item, as a row or as a tile with an icon.

use std::{ops::Range, time::SystemTime};

use backend_core::items::SortBy;
use gpui::{
    AccessibleAction, AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::tooltip::Tooltip;

use crate::files::{
    FolderView,
    cut::{has_cut, is_cut},
    draw::{
        dates::Dates,
        fit::{Measure, fitted},
    },
    sizes::{GAP, ROW_ICON, SIDE, TILE_SIDE},
    words::{size_of, type_of},
};
use crate::ui::theme::{Colors, colors};

/// The keyboard's frame and that of a drop. Always there, so that nothing moves when it gets its colour.
pub const FRAME: f32 = 2.;

/// What all items of one frame share.
pub struct Frame {
    pub colors: Colors,
    pub now: SystemTime,
    pub dates: Dates,
    /// The row with the keyboard, if it is on screen and the list has the keyboard.
    pub focused: Option<usize>,
    /// Whether that row says so.
    is_keyboard_used: bool,
    /// Whether any files were cut, here or elsewhere.
    has_cut: bool,
    measure: Measure,
}

impl Frame {
    pub fn new(view: &FolderView, rows: Range<usize>, window: &Window, cx: &Context<FolderView>) -> Self {
        let on_screen = view.rows.visible.get(rows.clone()).unwrap_or_default();
        let focused = view.focus.is_focused(window).then(|| view.selection.focused_row(on_screen)).flatten();
        Self {
            colors: colors(cx),
            now: SystemTime::now(),
            dates: view.dates(),
            focused: focused.map(|row| rows.start + row),
            is_keyboard_used: window.last_input_was_keyboard(),
            has_cut: has_cut(cx),
            measure: Measure::new(view.name_text(), cx),
        }
    }
}

impl FolderView {
    pub(in crate::files) fn row(
        &self,
        row: usize,
        frame: &Frame,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let position = self.rows.visible[row];
        let item = &self.rows.items[position];
        let is_strong = self.is_strong(position);
        let color = if is_strong { frame.colors.text } else { frame.colors.muted };
        let cell = |width: f32| div().w(px(width)).flex_none().truncate().text_size(px(self.text)).text_color(color);
        let marked = |by, width, text| self.marked(cell(width), by, item, text, frame);
        let date = |width| marked(SortBy::Date, width, frame.dates.text(item, frame.now));
        let kind = |width| match self.rows.bin.get(position) {
            Some(place) => self.origin(position, &place.original, cell(width)),
            None => marked(SortBy::Type, width, type_of(item)),
        };
        let name = self.shown_name(position);
        let within = self.indent(position);
        self.option(row, name.clone(), frame, cx)
            .w_full()
            .h(px(self.row))
            .rounded(px(11.))
            .gap(px(GAP))
            .px(px(SIDE - FRAME))
            .pl(px(SIDE - FRAME + within))
            .children(self.chevron(row, frame, cx))
            .child(self.row_picture(position, ROW_ICON, frame, window, cx))
            .child(
                div().flex_1().min_w_0().text_size(px(self.name_text())).font_weight(self.name_weight(position)).child(
                    self.name_and_folder(position, name, self.name_width() - ROW_ICON - GAP - within, frame, cx),
                ),
            )
            .children(self.column_width(SortBy::Type).map(kind))
            .children(self.column_width(SortBy::Date).map(date))
            .children(
                self.column_width(SortBy::Size)
                    .map(|width| self.marked(cell(width).text_right(), SortBy::Size, item, size_of(item), frame)),
            )
    }

    /// Where a deleted item was: the last two folders, and all of them at the pointer.
    fn origin(&self, position: usize, original: &std::path::Path, cell: Div) -> AnyElement {
        let Some(folder) = original.parent() else { return cell.into_any_element() };
        let names: Vec<_> = folder.iter().map(|name| name.to_string_lossy()).collect();
        // The first two are the drive and its root.
        let from = names.len().saturating_sub(2).max(2);
        let short = if names.len() > 2 { names[from..].join("\\") } else { folder.display().to_string() };
        let full = SharedString::from(folder.display().to_string());
        cell.id(("origin", position))
            .text_size(px(self.text - 1.))
            .child(short)
            .tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
            .into_any_element()
    }

    pub(in crate::files) fn tile_of(
        &self,
        row: usize,
        frame: &Frame,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let position = self.rows.visible[row];
        let tile = self.tile(self.icon_size);
        let name = self.shown_name(position);
        self.option(row, name.clone(), frame, cx)
            .w(px(tile.width))
            .h(px(tile.height))
            .flex_none()
            .flex_col()
            .rounded(px(14.))
            .pt(px(12. - FRAME))
            .px(px(TILE_SIDE - FRAME))
            .gap(px(9.))
            .child(
                div()
                    .h(px(tile.picture))
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(self.tile_picture(position, &tile, frame, window, cx)),
            )
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(self.tile_text()))
                    .font_weight(self.name_weight(position))
                    .child(self.name(position, name, self.tile_name_width(), frame, cx)),
            )
    }

    /// Selected, or being renamed.
    fn is_strong(&self, position: usize) -> bool {
        self.selection.is_selected(position) || self.is_renamed(position)
    }

    pub(in crate::files) fn name_weight(&self, position: usize) -> FontWeight {
        FontWeight(if self.selection.is_selected(position) && !self.is_renamed(position) { 620. } else { 500. })
    }

    /// What a row and a tile share: selection, the keyboard's place and a name for screen readers.
    pub(in crate::files) fn option(
        &self,
        row: usize,
        name: SharedString,
        frame: &Frame,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colors = frame.colors;
        let position = self.rows.visible[row];
        let has_keyboard = frame.focused == Some(row);
        let is_target = self.is_drop_target(position);
        let is_strong = self.is_strong(position) || is_target;
        let is_cut = || self.path(position).is_some_and(|path| is_cut(&path, cx));
        let is_pale = self.rows.items[position].hidden || (frame.has_cut && is_cut());
        let edge = if is_target {
            colors.accent.into()
        } else if has_keyboard && frame.is_keyboard_used && !self.is_renamed(position) {
            colors.accent_text.into()
        } else {
            gpui::transparent_black()
        };
        div()
            .id(("item", position))
            .group("row")
            .relative()
            .role(Role::ListBoxOption)
            .aria_label(name)
            .aria_selected(self.selection.is_selected(position))
            .aria_position_in_set(row + 1)
            .when(has_keyboard, |item| item.aria_active_descendant())
            .on_a11y_action(AccessibleAction::Click, {
                let view = cx.entity();
                move |_, _, cx| {
                    view.update(cx, |this, cx| {
                        if let Some(row) = this.row_of(position) {
                            this.selection.click(&this.rows.visible, row);
                            this.selection_changed(cx);
                        }
                    });
                }
            })
            .flex()
            .items_center()
            .border_2()
            .border_color(edge)
            // As in File Explorer.
            .when(is_pale, |item| item.opacity(0.55))
            .when(self.chosen.one_click, |item| item.cursor_pointer())
            .map(|item| if is_strong { item.bg(colors.selected) } else { item.hover(|item| item.bg(colors.raised)) })
    }

    /// The name in a room this wide. When a part is missing, the pointer shows it whole.
    pub(in crate::files) fn name(
        &self,
        position: usize,
        whole: SharedString,
        width: f32,
        frame: &Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(renaming) = self.rename_box(position, cx) {
            return renaming;
        }
        let lines = self.name_lines;
        let (name, is_cut) = fitted(&frame.measure, whole.clone(), px(width), lines);
        let text = match lines {
            1 => div().min_w_0().truncate().text_ellipsis_middle(),
            _ => div().w_full().overflow_hidden().text_ellipsis().line_clamp(lines),
        };
        let text = text.child(name);
        if !is_cut {
            return text.into_any_element();
        }
        text.id(("name", position))
            .tooltip(move |window, cx| Tooltip::new(whole.clone()).build(window, cx))
            .into_any_element()
    }

    pub(in crate::files) fn shown_name(&self, position: usize) -> SharedString {
        SharedString::new(self.rows.items[position].shown_name(self.chosen.endings))
    }
}
