//! Where the list is scrolled to, and bringing items into view.
//!
//! Lines go down, or down and then on in the next column to the right. The list only ever scrolls one way,
//! so a place in it is one number.

use gpui::{Pixels, Point, ScrollStrategy, point, px};

use super::{FolderView, sizes::NAMES_GAP};

impl FolderView {
    pub(super) fn scrolled(&self) -> f32 {
        let offset = self.scroll.0.borrow().base_handle.offset();
        f32::from(if self.is_sideways() { -offset.x } else { -offset.y }).max(0.)
    }

    pub(super) fn scroll_to(&self, to: f32) {
        let to = px(-to.max(0.));
        let offset = if self.is_sideways() { point(to, px(0.)) } else { point(px(0.), to) };
        self.scroll.0.borrow().base_handle.set_offset(offset);
    }

    /// The top left corner of a line, from the start of the content.
    pub(super) fn corner(&self, line: usize) -> Point<Pixels> {
        let (column, down) = (line / self.lines_down(), line % self.lines_down());
        point(px(column as f32 * (self.names_width() + NAMES_GAP)), px(down as f32 * self.line_height()))
    }

    /// How far to scroll until this line comes first.
    pub(super) fn start_of(&self, line: usize) -> f32 {
        let corner = self.corner(line);
        f32::from(if self.is_sideways() { corner.x } else { corner.y })
    }

    /// The first line on screen when the list is scrolled this far.
    pub(super) fn first_line(&self, scrolled: f32) -> usize {
        if self.is_sideways() {
            (scrolled / (self.names_width() + NAMES_GAP)) as usize * self.lines_down()
        } else {
            (scrolled / self.line_height()) as usize
        }
    }

    /// The line at a point of the content that is not above or left of it.
    pub(super) fn line_at(&self, at: Point<Pixels>) -> Option<usize> {
        let down = (f32::from(at.y) / self.line_height()) as usize;
        if !self.is_sideways() {
            return Some(down);
        }
        let (x, width) = (f32::from(at.x), self.names_width());
        let step = width + NAMES_GAP;
        // The room between two columns belongs to neither, and below the last line is nothing.
        (x % step < width && down < self.lines_down()).then(|| (x / step) as usize * self.lines_down() + down)
    }

    pub(super) fn reveal(&self, row: usize) {
        let first = self.line_of(row);
        if self.is_sideways() {
            let (start, now) = (self.start_of(first), self.scrolled());
            let last = start + self.names_width() + 2. * self.left() - self.width;
            // In a narrow pane the start of a name counts more than its end.
            return self.scroll_to(now.max(last).min(start));
        }
        let is_above = self.start_of(first) < self.scrolled();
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
    pub(super) fn set_size(&mut self, (width, height): (f32, f32)) {
        self.keep_first_row(|this| (this.width, this.height) = (width, height));
    }

    pub(super) fn keep_first_row(&mut self, change: impl FnOnce(&mut Self)) {
        let top = self.first_line(self.scrolled());
        let first = self.rows_from(top).start;
        change(self);
        // At the very top, the title stays in view as well.
        self.scroll_to(if top == 0 { 0. } else { self.start_of(self.line_of(first)) });
    }
}
