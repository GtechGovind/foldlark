//! Many columns of names side by side. They scroll sideways, and only the columns on screen are drawn.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Stateful, StatefulInteractiveElement,
    Styled, Window, div, px,
};

use crate::files::{
    FolderView,
    draw::items::Frame,
    git::MARK,
    sizes::{NAMES_GAP, SIDE, SMALL_ICON},
};

/// Between the icon and the name.
const ICON_GAP: f32 = 9.;
/// Beside the name. The frame around the item is on both sides.
const BESIDE_NAME: f32 = SIDE + 4. + SMALL_ICON + ICON_GAP;

impl FolderView {
    /// The columns that can be seen, inside a space as wide as all of them.
    pub(in crate::files) fn name_columns(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (down, step) = (self.lines_down(), self.names_width() + NAMES_GAP);
        let count = self.drawn_lines().div_ceil(down);
        let first = ((self.scrolled() / step) as usize).min(count);
        let last = (((self.scrolled() + self.width) / step) as usize + 1).min(count);
        let lines = self.draw_lines(first * down..(last * down).min(self.drawn_lines()), window, cx);
        let mut lines = lines.into_iter();
        let columns = (first..last).map(|column| {
            div()
                .absolute()
                .top_0()
                .left(px(column as f32 * step))
                .w(px(step - NAMES_GAP))
                .children(lines.by_ref().take(down).collect::<Vec<_>>())
        });
        let all =
            div().relative().flex_none().h_full().w(px(count as f32 * step)).children(columns.collect::<Vec<_>>());
        div()
            .id("rows")
            .size_full()
            .px(px(self.left()))
            .flex()
            .overflow_x_scroll()
            .track_scroll(&self.scroll.0.borrow().base_handle)
            .child(all)
            .into_any_element()
    }

    /// One item with nothing but its icon and name.
    pub(in crate::files) fn short_row(
        &self,
        row: usize,
        frame: &Frame,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let position = self.rows.visible[row];
        let name = self.shown_name(position);
        let mark = self.git_mark(position, &frame.colors);
        let signs = self.signs(position, frame, cx);
        let beside = signs.as_ref().map_or(0., |(_, width)| width + ICON_GAP);
        let room = self.names_width() - BESIDE_NAME - beside - if mark.is_some() { MARK + ICON_GAP } else { 0. };
        self.option(row, self.spoken_name(position, frame), frame, cx)
            .w_full()
            .h(px(self.line_height()))
            .rounded(px(8.))
            .gap(px(ICON_GAP))
            .px(px(SIDE / 2.))
            .child(self.row_picture(position, SMALL_ICON, frame, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(self.name_text()))
                    .font_weight(self.name_weight(position))
                    .child(self.name(position, name, room, frame, cx)),
            )
            .children(signs.map(|(signs, _)| signs))
            .children(mark)
    }

    /// Where the wheel and two fingers sideways can still go. `x` is how far the fingers moved to the right.
    pub fn can_scroll_sideways(&self, x: f32) -> bool {
        let most = self.scroll.0.borrow().base_handle.max_offset().x.max(Pixels::ZERO);
        self.is_sideways() && if x > 0. { self.scrolled() > 0. } else { px(self.scrolled()) < most }
    }
}
