//! Draws one item, as a row or as a tile with an icon.

use std::{ops::Range, sync::Arc, time::SystemTime};

use backend_core::{
    items::{ItemKind, SortBy},
    navigation::Place,
    organise::{Marks, Organised},
};
use backend_engine::git::State;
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
    git::MARK,
    sizes::{GAP, ROW_ICON, SIDE, TILE_SIDE},
    words::{pretends, size_of, type_of},
};
use crate::{
    tools,
    ui::{
        icons::icon,
        theme::{Colors, colors},
    },
};

/// The keyboard's frame and that of a drop. Always there, so that nothing moves when it gets its colour.
pub const FRAME: f32 = 2.;
/// The sign before a name that pretends, the mark of Git behind a name, and the room beside each.
const WARNING: f32 = 15.;
const WARNING_GAP: f32 = 6.;
const MARK_GAP: f32 = 8.;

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
    /// Tags and notes, when something in this folder has any.
    marks: Option<Arc<Organised>>,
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
            marks: Some(tools::now(cx)).filter(|now| match &view.place {
                Place::Folder(_) if !view.rows.below.folders.is_empty() => !now.marked.is_empty(),
                Place::Folder(folder) => now.inside(folder).is_some(),
                place => matches!(place, Place::List(_)),
            }),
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
        let mark = self.git_mark(position, &frame.colors);
        let signs = self.signs(position, frame, cx);
        let beside = signs.as_ref().map_or(0., |(_, width)| width + MARK_GAP)
            + if mark.is_some() { MARK + MARK_GAP } else { 0. };
        let room = self.name_width() - ROW_ICON - GAP - within - beside;
        self.option(row, self.spoken_name(position, frame), frame, cx)
            .w_full()
            .h(px(self.row))
            .rounded(px(11.))
            .gap(px(GAP))
            .px(px(SIDE - FRAME))
            .pl(px(SIDE - FRAME + within))
            .children(self.chevron(row, frame, cx))
            .child(self.row_picture(position, ROW_ICON, frame, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(!self.is_renamed(position), |cell| cell.flex().items_center().gap(px(MARK_GAP)))
                    .text_size(px(self.name_text()))
                    .font_weight(self.name_weight(position))
                    .child(self.name_and_folder(position, name, room, frame, cx))
                    .children(signs.map(|(signs, _)| signs))
                    .children(mark),
            )
            .children(self.sum(position))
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
        self.option(row, self.spoken_name(position, frame), frame, cx)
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
            .children(self.corner_signs(position, frame, cx))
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
        let is_pale = self.rows.items[position].hidden
            || self.git_state(position) == Some(State::Ignored)
            || (frame.has_cut && is_cut());
        let edge = if is_target {
            colors.accent.into()
        } else if has_keyboard && frame.is_keyboard_used && !self.is_renamed(position) {
            colors.accent_text.into()
        } else {
            gpui::transparent_black()
        };
        div()
            .id(("item", position))
            .relative()
            .group("row")
            .relative()
            .role(Role::ListBoxOption)
            .aria_label(self.with_git_words(position, &name))
            .when_some(self.pretends(position), |item, text| item.aria_description(text))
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
        let width = if self.pretends(position).is_some() { width - WARNING - WARNING_GAP } else { width };
        let lines = self.name_lines;
        let (name, is_cut) = fitted(&frame.measure, whole.clone(), px(width), lines);
        let text = match lines {
            1 => div().min_w_0().truncate().text_ellipsis_middle(),
            _ => div().w_full().overflow_hidden().text_ellipsis().line_clamp(lines),
        };
        let text = text.child(name);
        if !is_cut {
            return self.with_warning(position, text.into_any_element(), frame);
        }
        let text = text.id(("name", position)).tooltip(move |window, cx| Tooltip::new(whole.clone()).build(window, cx));
        self.with_warning(position, text.into_any_element(), frame)
    }

    /// The sign before a name that pretends to be another kind.
    fn with_warning(&self, position: usize, name: AnyElement, frame: &Frame) -> AnyElement {
        let Some(warning) = self.pretends(position) else { return name };
        let sign = div()
            .id(("pretends", position))
            .flex_none()
            .child(icon("warning", px(WARNING)).text_color(frame.colors.danger))
            .tooltip(move |window, cx| Tooltip::new(warning).build(window, cx));
        div().flex().items_center().gap(px(WARNING_GAP)).min_w_0().child(sign).child(name).into_any_element()
    }

    /// The warning about a file whose name pretends to be another kind.
    fn pretends(&self, position: usize) -> Option<&'static str> {
        let item = &self.rows.items[position];
        (item.kind == ItemKind::File).then(|| pretends(&item.name)).flatten()
    }

    pub(in crate::files) fn shown_name(&self, position: usize) -> SharedString {
        let item = &self.rows.items[position];
        if self.pretends(position).is_some() {
            // The whole name, with its letters in their real order.
            let is_turning = |sign: char| matches!(sign, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
            return SharedString::from(item.name.replace(is_turning, ""));
        }
        SharedString::new(item.shown_name(self.chosen.endings))
    }

    #[cfg(test)]
    pub(in crate::files) fn name_and_warning(&self, position: usize) -> (SharedString, bool) {
        (self.shown_name(position), self.pretends(position).is_some())
    }

    /// The tags and the note of an item.
    fn marks<'a>(&self, position: usize, frame: &'a Frame) -> Option<(&'a Organised, &'a Marks)> {
        let now = frame.marks.as_deref()?;
        Some((now, now.of(&self.path(position)?)?))
    }

    /// The small shapes beside a name, and how wide they are.
    pub(in crate::files) fn signs(&self, position: usize, frame: &Frame, cx: &Context<Self>) -> Option<(Div, f32)> {
        let (now, marks) = self.marks(position, frame)?;
        tools::signs(now, marks, cx)
    }

    /// The shapes and the mark of Git in the corner of a tile.
    pub(in crate::files) fn corner_signs(&self, position: usize, frame: &Frame, cx: &Context<Self>) -> Option<Div> {
        let (signs, mark) = (self.signs(position, frame, cx), self.git_mark(position, &frame.colors));
        let corner = || div().absolute().top(px(8.)).right(px(8.)).flex().items_center().gap(px(4.));
        (signs.is_some() || mark.is_some()).then(|| corner().children(signs.map(|(signs, _)| signs)).children(mark))
    }

    /// The name with its tags, because a screen reader does not see the shapes.
    pub(in crate::files) fn spoken_name(&self, position: usize, frame: &Frame) -> SharedString {
        let name = self.shown_name(position);
        match self.marks(position, frame) {
            Some((now, marks)) => tools::spoken(&name, now, marks).into(),
            None => name,
        }
    }
}
