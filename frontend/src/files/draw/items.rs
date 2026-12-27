//! Draws one item, as a row or as a tile with an icon.

use std::{ops::Range, sync::Arc, time::SystemTime};

use backend_core::{
    items::SortBy,
    navigation::Place,
    organise::{Marks, Organised},
};
use gpui::{
    AccessibleAction, AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::tooltip::Tooltip;

use crate::files::{
    FolderView,
    cut::{has_cut, is_cut},
    sizes::{GAP, SIDE},
    words::{changed, deleted, size_of, type_of},
};
use crate::{
    tools,
    ui::theme::{Colors, colors},
};

/// The keyboard's frame and that of a drop. Always there, so that nothing moves when it gets its colour.
const FRAME: f32 = 2.;

/// What all items of one frame share.
pub struct Frame {
    pub colors: Colors,
    now: SystemTime,
    /// The row with the keyboard, if it is on screen and the list has the keyboard.
    focused: Option<usize>,
    /// Whether that row says so.
    is_keyboard_used: bool,
    /// Whether any files were cut, here or elsewhere.
    has_cut: bool,
    /// Tags and notes, when something in this folder has any.
    marks: Option<Arc<Organised>>,
}

impl Frame {
    pub fn new(view: &FolderView, rows: Range<usize>, window: &Window, cx: &Context<FolderView>) -> Self {
        let on_screen = view.rows.visible.get(rows.clone()).unwrap_or_default();
        let focused = view.focus.is_focused(window).then(|| view.selection.focused_row(on_screen)).flatten();
        Self {
            colors: colors(cx),
            now: SystemTime::now(),
            focused: focused.map(|row| rows.start + row),
            is_keyboard_used: window.last_input_was_keyboard(),
            has_cut: has_cut(cx),
            marks: Some(tools::now(cx)).filter(|now| match &view.place {
                Place::Folder(folder) => now.inside(folder).is_some(),
                place => matches!(place, Place::List(_)),
            }),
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
        let in_bin = self.place == Place::RecycleBin;
        let date = |width| {
            cell(width).child(if in_bin {
                deleted(item.modified, frame.now, self.clock_offset)
            } else {
                changed(item.modified, frame.now, self.clock_offset, !self.rows.groups.is_empty())
            })
        };
        let kind = |width| match self.rows.bin.get(position) {
            Some(place) => self.origin(position, &place.original, cell(width)),
            None => cell(width).child(type_of(item)).into_any_element(),
        };
        let name = self.shown_name(position);
        self.option(row, self.spoken_name(position, frame), frame, cx)
            .w_full()
            .h(px(self.row))
            .rounded(px(11.))
            .gap(px(GAP))
            .px(px(SIDE - FRAME))
            .child(self.row_picture(position, frame, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(self.text + 0.5))
                    .font_weight(self.name_weight(position))
                    .child(self.name(position, name, cx))
                    .children(self.signs(position, frame, cx)),
            )
            .children(self.column_width(SortBy::Type).map(kind))
            .children(self.column_width(SortBy::Date).map(date))
            .children(self.column_width(SortBy::Size).map(|width| cell(width).text_right().child(size_of(item))))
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
        let tile = self.tile(self.icons.unwrap_or(self.last_icons));
        let name = self.shown_name(position);
        self.option(row, self.spoken_name(position, frame), frame, cx)
            .relative()
            .children(
                self.signs(position, frame, cx).map(|signs| div().absolute().top(px(8.)).right(px(8.)).child(signs)),
            )
            .w(px(tile.width))
            .h(px(tile.height))
            .flex_none()
            .flex_col()
            .rounded(px(14.))
            .pt(px(12. - FRAME))
            .px(px(10. - FRAME))
            .gap(px(9.))
            .child(
                div()
                    .h(px(tile.picture))
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(self.tile_picture(position, frame, window, cx)),
            )
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(self.tile_text()))
                    .font_weight(self.name_weight(position))
                    .child(self.name(position, name, cx)),
            )
    }

    /// Selected, or being renamed.
    fn is_strong(&self, position: usize) -> bool {
        self.selection.is_selected(position) || self.is_renamed(position)
    }

    fn name_weight(&self, position: usize) -> FontWeight {
        FontWeight(if self.selection.is_selected(position) && !self.is_renamed(position) { 620. } else { 500. })
    }

    /// What a row and a tile share: selection, the keyboard's place and a name for screen readers.
    fn option(&self, row: usize, name: SharedString, frame: &Frame, cx: &mut Context<Self>) -> Stateful<Div> {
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

    fn name(&self, position: usize, name: SharedString, cx: &mut Context<Self>) -> AnyElement {
        match self.rename_box(position, cx) {
            Some(renaming) => renaming,
            None => div().min_w_0().truncate().child(name).into_any_element(),
        }
    }

    /// The tags and the note of an item.
    fn marks<'a>(&self, position: usize, frame: &'a Frame) -> Option<(&'a Organised, &'a Marks)> {
        let now = frame.marks.as_deref()?;
        Some((now, now.of(&self.path(position)?)?))
    }

    /// The small shapes beside a name.
    fn signs(&self, position: usize, frame: &Frame, cx: &Context<Self>) -> Option<Div> {
        let (now, marks) = self.marks(position, frame)?;
        tools::signs(now, marks, cx)
    }

    /// The name with its tags, because a screen reader does not see the shapes.
    fn spoken_name(&self, position: usize, frame: &Frame) -> SharedString {
        let name = self.shown_name(position);
        match self.marks(position, frame) {
            Some((now, marks)) => tools::spoken(&name, now, marks).into(),
            None => name,
        }
    }

    fn shown_name(&self, position: usize) -> SharedString {
        SharedString::new(self.rows.items[position].shown_name(self.chosen.endings))
    }
}
