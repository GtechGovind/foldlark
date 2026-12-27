//! Where the list is scrolled to, and bringing items into view.

use gpui::{ScrollStrategy, point, px};

use super::FolderView;

impl FolderView {
    pub(super) fn scrolled(&self) -> f32 {
        f32::from(-self.scroll.0.borrow().base_handle.offset().y).max(0.)
    }

    pub(super) fn scroll_to(&self, down: f32) {
        self.scroll.0.borrow().base_handle.set_offset(point(px(0.), px(-down.max(0.))));
    }

    pub(super) fn reveal(&self, row: usize) {
        let first = self.line_of(row);
        let is_above = first as f32 * self.line_height() < self.scrolled();
        // With the first row, the title above it comes into view too. Icons take several lines.
        let line = match row {
            0 => 0,
            _ if is_above => first,
            _ => first + self.lines_in_row() - 1,
        };
        self.scroll.scroll_to_item(line, ScrollStrategy::Nearest);
    }

    pub(super) fn reveal_focused(&self) {
        if let Some(row) = self.selection.focused_row(&self.rows.visible) {
            self.reveal(row);
        }
    }

    /// The first item on screen stays there when another number of icons fits.
    pub(super) fn set_width(&mut self, width: f32) {
        self.keep_first_row(|this| this.width = width);
    }

    pub(super) fn keep_first_row(&mut self, change: impl FnOnce(&mut Self)) {
        let top = (self.scrolled() / self.line_height()) as usize;
        let first = self.rows_from(top).start;
        change(self);
        // At the very top, the title stays in view as well.
        self.scroll_to(if top == 0 { 0. } else { self.line_of(first) as f32 * self.line_height() });
    }
}
