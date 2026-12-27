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
    words::age,
};
use crate::{
    tools,
    ui::{
        text::{number, t},
        theme::colors,
    },
};

impl FolderView {
    pub(in crate::files) fn list(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let mut lines = uniform_list(
            "rows",
            self.drawn_lines(),
            cx.processor(|this, lines: Range<usize>, window, cx| this.draw_lines(lines, window, cx)),
        )
        .track_scroll(&self.scroll)
        .size_full()
        .px(px(self.left()))
        .pt(px(self.top()));
        // Fingers that move sideways go back and forward. Without this they would scroll the rows.
        lines.style().restrict_scroll_to_axis = Some(true);
        let place = match &self.place {
            Place::Folder(_) => self.place_name(),
            Place::List(id) => tools::now(cx).list(*id).map(|list| list.name.clone()).unwrap_or_default(),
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
            .child(Scrollbar::vertical(&self.scroll))
            .when(needs_frame, |list| {
                let frame = div().absolute().size_full().rounded(px(11.)).border_2().border_color(colors.accent_text);
                list.child(frame)
            })
    }

    /// The mouse may leave the list while it draws a box or drags files, so this hears it in the whole window.
    fn watch_mouse_and_width(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let measured = view.clone();
        canvas(
            move |bounds, _, cx| {
                let width = f32::from(bounds.size.width);
                if measured.read(cx).width != width {
                    cx.defer(move |cx| {
                        measured.update(cx, |this, cx| {
                            this.set_width(width);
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

    fn draw_lines(&mut self, lines: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let empty = || div().w_full().h(px(self.line_height())).into_any_element();
        // Twice in each frame, the list asks for its first line only to learn how high a line is.
        if lines == (0..1) && self.drawn_lines() > 1 {
            return vec![empty()];
        }
        let (count, top) = (self.line_count(), lines.start);
        let last = lines.end.min(count).checked_sub(1).map_or(0, |last| self.rows_from(last).end);
        let rows = self.rows_from(top).start..last;
        let rows = if rows.is_empty() { 0..0 } else { rows };
        self.drawn(rows.clone(), window, cx);
        let frame = Frame::new(self, rows, window, cx);
        lines
            .map(|at| match self.line(at) {
                Some(Line::Title(group)) => self.group_title(group, cx),
                Some(Line::Items { rows, .. }) if self.icons.is_none() => {
                    self.row(rows.start, &frame, window, cx).into_any_element()
                }
                // A row of icons hangs down over its other lines. The one at the top may hang from above.
                Some(Line::Items { rows, above }) if above == 0 || at == top => {
                    let tiles: Vec<_> = rows.map(|row| self.tile_of(row, &frame, window, cx)).collect();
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
    fn group_title(&self, group: usize, cx: &Context<Self>) -> AnyElement {
        let Some(group) = self.rows.groups.get(group) else { return div().into_any_element() };
        let name = age(group.age);
        div()
            .w_full()
            .h(px(self.line_height()))
            .flex()
            .items_end()
            .gap(px(8.))
            .px(px(self.edge() + SIDE - self.left()))
            .pb(px(6.))
            .text_size(px(self.text - 1.))
            .text_color(colors(cx).muted)
            .child(
                div()
                    .id("group")
                    .role(Role::Heading)
                    .aria_label(name.clone())
                    .truncate()
                    .font_weight(FontWeight(640.))
                    .child(name),
            )
            .child(div().font_weight(FontWeight(480.)).child(number(group.items)))
            .into_any_element()
    }
}
