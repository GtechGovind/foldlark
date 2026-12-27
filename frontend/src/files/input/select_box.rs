//! Selecting by drawing a box around items.

use std::time::Duration;

use gpui::{Bounds, Context, Pixels, Point, Task, Window, point, px, size};

use crate::files::{
    FolderView,
    input::mouse::Press,
    lines::Line,
    sizes::{NAMES_GAP, NAMES_WIDTH},
};

/// How often the list scrolls while a box is held outside it.
const SCROLL_EVERY: Duration = Duration::from_millis(16);

pub struct SelectionBox {
    /// Corners in the content, so scrolling makes the box larger.
    from: Point<Pixels>,
    to: Point<Pixels>,
    mouse: Point<Pixels>,
    _scroller: Task<()>,
}

impl FolderView {
    pub(in crate::files) fn start_box(
        &mut self,
        press: &Press,
        to: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.selection.start_box(press.keep);
        // Outside the list, the box scrolls it even when the mouse holds still.
        let scroller = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(SCROLL_EVERY).await;
                if this.update(cx, |this, cx| this.scroll_with_box(cx)).is_err() {
                    break;
                }
            }
        });
        let from = self.in_content(press.at);
        self.pointer.boxed = Some(SelectionBox { from, to: from, mouse: to, _scroller: scroller });
        self.move_box(to, cx);
    }

    pub(in crate::files) fn move_box(&mut self, mouse: Point<Pixels>, cx: &mut Context<Self>) {
        let to = self.in_content(mouse);
        let Some(boxed) = &mut self.pointer.boxed else { return };
        (boxed.to, boxed.mouse) = (to, mouse);
        let (from, to) = (boxed.from.min(&to), boxed.from.max(&to));
        if self.is_sideways() {
            return self.box_names(from, to, cx);
        }
        let (across, height) = (self.in_a_row(), self.line_height());
        let lines = |from: Pixels, to: Pixels, size: f32, most: usize| {
            let (from, to) = (f32::from(from), f32::from(to));
            if to < 0. { 0..0 } else { (from.max(0.) / size) as usize..((to / size) as usize + 1).min(most) }
        };
        let down = lines(from.y, to.y, height, self.line_count());
        let sideways = if self.icons().is_some() { lines(from.x, to.x, self.tile_step(), across) } else { 0..1 };
        let first = down.start;
        let rows: Vec<usize> = down
            .filter_map(|line| match self.line(line) {
                // A row of icons takes several lines, and counts once.
                Some(Line::Items { rows, above }) if above == 0 || line == first => Some(rows),
                _ => None,
            })
            .flat_map(|rows| rows.start + sideways.start..(rows.start + sideways.end).min(rows.end))
            .collect();
        self.selection.drag_box(&self.rows.visible, rows);
        self.selection_changed(cx);
    }

    /// The names that the box touches, in every column under it.
    fn box_names(&mut self, from: Point<Pixels>, to: Point<Pixels>, cx: &mut Context<Self>) {
        let (step, height, down) = (NAMES_WIDTH + NAMES_GAP, self.line_height(), self.lines_down());
        let at = |place: Pixels, size: f32| (f32::from(place).max(0.) / size) as usize;
        let columns = at(from.x + px(NAMES_GAP), step)..=at(to.x, step).min(self.line_count() / down);
        let lines = at(from.y, height)..=at(to.y, height).min(down - 1);
        let is_above = to.x < px(0.) || to.y < px(0.);
        let rows: Vec<usize> = columns
            .filter(|_| !is_above)
            .flat_map(|column| lines.clone().map(move |line| column * down + line))
            .filter_map(|line| match self.line(line) {
                Some(Line::Items { rows, .. }) => Some(rows.start),
                _ => None,
            })
            .collect();
        self.selection.drag_box(&self.rows.visible, rows);
        self.selection_changed(cx);
    }

    fn scroll_with_box(&mut self, cx: &mut Context<Self>) {
        let Some(boxed) = &self.pointer.boxed else { return };
        let (bounds, mouse) = (self.list_bounds(), boxed.mouse);
        let is_sideways = self.is_sideways();
        let past = if is_sideways {
            (mouse.x - bounds.right()).max(px(0.)) + (mouse.x - bounds.left()).min(px(0.))
        } else {
            (mouse.y - bounds.bottom()).max(px(0.)) + (mouse.y - bounds.top()).min(px(0.))
        };
        let past = f32::from(past);
        if past != 0. {
            let most = if is_sideways {
                f32::from(self.scroll.0.borrow().base_handle.max_offset().x)
            } else {
                let lines = self.drawn_lines() as f32;
                (lines * self.line_height() + self.top() - f32::from(bounds.size.height)).max(0.)
            };
            // Further outside is faster.
            self.scroll_to((self.scrolled() + past.clamp(-60., 60.) / 2.).min(most));
            self.move_box(mouse, cx);
        }
    }

    pub(in crate::files) fn end_box(&mut self, cx: &mut Context<Self>) {
        self.pointer.boxed = None;
        self.selection.end_box();
        self.selection_changed(cx);
    }

    /// Where to draw the box, inside the list.
    pub(in crate::files) fn box_bounds(&self) -> Option<Bounds<Pixels>> {
        let boxed = self.pointer.boxed.as_ref()?;
        let (from, to) = (boxed.from.min(&boxed.to), boxed.from.max(&boxed.to));
        let origin = from + point(px(self.left()), px(self.top())) - self.offset();
        Some(Bounds::new(origin, size(to.x - from.x, to.y - from.y)))
    }
}
