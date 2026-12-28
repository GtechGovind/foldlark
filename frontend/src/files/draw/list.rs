//! The list around the items: its lines, the titles of groups and the selection box.

use std::ops::Range;

use backend_core::navigation::Place;
use gpui::{
    AnyElement, Context, ExternalPaths, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder, px, uniform_list,
};
use gpui_component::scroll::Scrollbar;

use crate::files::{
    FolderView,
    draw::items::Frame,
    lines::Line,
    sizes::{BETWEEN, SIDE},
    words::group_name,
};
use crate::{
    tools,
    ui::{
        icons::icon,
        text::{number, t},
        theme::colors,
    },
};

impl FolderView {
    pub(in crate::files) fn list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let lines = if self.is_sideways() { self.name_columns(window, cx) } else { self.lines_below(cx) };
        let place = match &self.place {
            Place::Folder(_) => self.place_name(),
            Place::Photos => t("window.photos").to_owned(),
            Place::List(list) => tools::name_of(list, cx),
            _ => t("files.bin").to_owned(),
        };
        // The row with the keyboard has its own frame, so one around the list would only be loud.
        let needs_frame = !self.has_focused_row && window.last_input_was_keyboard() && self.focus.is_focused(window);
        div()
            .id("list")
            .role(Role::ListBox)
            .aria_label(place)
            .aria_size_of_set(self.rows.visible.len())
            .track_focus(&self.focus)
            .tab_index(0)
            .key_context("FileList")
            .flex_1()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .on_any_mouse_down(cx.listener(Self::mouse_down))
            .on_drag_move::<ExternalPaths>(cx.listener(Self::files_over))
            .on_drop::<ExternalPaths>(cx.listener(Self::files_dropped))
            .on_file_drop_exit(cx.listener(|this, _, _, cx| {
                this.pointer.over = None;
                cx.notify();
            }))
            .child(match self.message(cx) {
                Some(message) => message,
                None => self.first_rise(lines, cx),
            })
            .child(self.watch_mouse_and_width(cx))
            .children(self.box_bounds().map(|bounds| {
                div()
                    .absolute()
                    .left(bounds.origin.x)
                    .top(bounds.origin.y)
                    .w(bounds.size.width)
                    .h(bounds.size.height)
                    .border_1()
                    .border_color(colors.accent)
                    .bg(gpui::Rgba { a: 0.12, ..colors.accent })
            }))
            .children(self.pen_card(cx))
            .child(if self.is_sideways() {
                Scrollbar::horizontal(&self.scroll.0.borrow().base_handle)
            } else {
                Scrollbar::vertical(&self.scroll)
            })
            .when(needs_frame, |list| {
                let frame = div().absolute().size_full().rounded(px(11.)).border_2().border_color(colors.accent_text);
                list.child(frame)
            })
    }

    /// One line below the other.
    fn lines_below(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut lines = uniform_list(
            "rows",
            self.drawn_lines(),
            cx.processor(|this, lines: Range<usize>, window, cx| {
                // Twice in each frame, the list asks for its first line only to learn how high a line is.
                if lines == (0..1) && this.drawn_lines() > 1 {
                    return vec![div().w_full().h(px(this.line_height())).into_any_element()];
                }
                this.draw_lines(lines, window, cx)
            }),
        )
        .track_scroll(&self.scroll)
        .size_full()
        .px(px(self.left()))
        .pt(px(self.top()));
        // Fingers that move sideways go back and forward. Without this they would scroll the rows.
        lines.style().restrict_scroll_to_axis = Some(true);
        lines.into_any_element()
    }

    /// The mouse may leave the list while it draws a box or drags files, so this hears it in the whole window.
    fn watch_mouse_and_width(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let measured = view.clone();
        canvas(
            move |bounds, _, cx| {
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let now = measured.read(cx);
                if (now.width, now.height) != size {
                    cx.defer(move |cx| {
                        measured.update(cx, |this, cx| {
                            this.set_size(size);
                            this.room_changed(size.0, cx);
                            cx.notify();
                        });
                    });
                }
            },
            move |_, (), window, _| Self::follow_mouse(&view, window),
        )
        .absolute()
        .size_full()
    }

    /// The lines with items, then placeholders for those that still come, or a little room at the end.
    pub(in crate::files) fn drawn_lines(&self) -> usize {
        match (self.line_count(), self.waiting_rows()) {
            (0, 0) => 0,
            (lines, waiting) => lines + (waiting * self.lines_in_row()).max(1),
        }
    }

    pub(in crate::files) fn draw_lines(
        &mut self,
        lines: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (count, top) = (self.line_count(), lines.start);
        let last = lines.clone().rev().find_map(|line| match self.line(line) {
            Some(Line::Items { rows, .. }) => Some(rows.end),
            _ => None,
        });
        let last = last.unwrap_or(0);
        let rows = self.rows_from(top).start..last;
        let rows = if rows.is_empty() { 0..0 } else { rows };
        self.drawn(rows.clone(), window, cx);
        self.work_out_sums(rows.clone(), cx);
        self.read_properties(rows.clone(), cx);
        self.fill_added(rows.clone(), cx);
        let frame = Frame::new(self, rows, window, cx);
        lines
            .map(|at| match self.line(at) {
                Some(Line::Title(group)) => self.group_title(group, cx),
                Some(Line::Items { rows, .. }) if self.is_sideways() => {
                    self.short_row(rows.start, &frame, window, cx).into_any_element()
                }
                Some(Line::Items { rows, .. }) if !self.is_grid() => {
                    self.row(rows.start, &frame, window, cx).into_any_element()
                }
                // A row of icons hangs down over its other lines. The one at the top may hang from above.
                Some(Line::Items { rows, above }) if above == 0 || at == top => {
                    let tiles: Vec<_> = rows.map(|row| self.any_tile(row, &frame, window, cx)).collect();
                    let row = div()
                        .absolute()
                        .left_0()
                        .top(px(-(above as f32) * self.line_height()))
                        .flex()
                        .gap(px(BETWEEN))
                        .children(tiles);
                    div().relative().w_full().h(px(self.line_height())).child(row).into_any_element()
                }
                None if self.waiting_rows() > 0 && (at - count).is_multiple_of(self.lines_in_row()) => {
                    self.waiting_row((at - count) / self.lines_in_row(), cx)
                }
                _ => div().w_full().h(px(self.line_height())).into_any_element(),
            })
            .collect()
    }

    /// Such as "Yesterday 12".
    ///
    /// A click folds the group, and once more unfolds it.
    fn group_title(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(group) = self.rows.groups.get(at) else { return div().into_any_element() };
        let name = group_name(&group.common);
        let (arrow, common) = (if group.is_folded { "chevron-right" } else { "chevron-down" }, group.common.clone());
        div()
            .id(("group", at))
            .role(Role::Heading)
            .aria_label(name.clone())
            .aria_expanded(!group.is_folded)
            .tab_index(0)
            .cursor_pointer()
            .hover(|title| title.text_color(colors(cx).text))
            .focus_visible(|title| title.text_color(colors(cx).accent_text))
            .on_click(cx.listener(move |this, _, _, cx| this.fold(&common, cx)))
            .w_full()
            .h(px(self.line_height()))
            .flex()
            .items_end()
            .gap(px(8.))
            .px(px(if self.is_sideways() { SIDE / 2. } else { self.edge() + SIDE - self.left() }))
            .pb(px(6.))
            .text_size(px(self.text - 1.))
            .text_color(colors(cx).muted)
            .child(icon(arrow, px(self.text + 1.)).mr(px(-3.)))
            .child(div().truncate().font_weight(FontWeight(640.)).child(name))
            .child(div().font_weight(FontWeight(480.)).child(number(group.items)))
            .into_any_element()
    }
}
