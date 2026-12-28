//! Tiles with a small picture and what matters most beside it: the name, the type, the size and the date.

use backend_core::items::SortBy;
use backend_core::settings::ViewAs;
use gpui::{Context, Div, ParentElement, Stateful, Styled, Window, div, px};

use crate::files::{
    FolderView,
    draw::items::{FRAME, Frame},
    sizes::{GAP, TILE_SIDE},
    words::{size_of, type_of},
};

impl FolderView {
    /// One item of a view with several beside each other.
    pub(in crate::files) fn any_tile(
        &self,
        row: usize,
        frame: &Frame,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        match self.view_as {
            ViewAs::Tiles => self.facts_of(row, frame, window, cx),
            _ => self.tile_of(row, frame, window, cx),
        }
    }

    fn facts_of(&self, row: usize, frame: &Frame, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let position = self.rows.visible[row];
        let item = &self.rows.items[position];
        let tile = self.fact_tile();
        let (picture, _) = tile.thumbnail;
        let room = tile.width - 2. * TILE_SIDE - picture - GAP;
        let name = self.shown_name(position);
        // Where it is says more than what it is, and the picture shows that anyway.
        let folder = self.folder_below(position);
        let second = folder.map_or_else(|| type_of(item), |folder| folder.display().to_string());
        let line = || div().truncate().text_size(px(self.text - 1.)).text_color(frame.colors.muted);
        // Whichever is there: folders have no size.
        let facts = [size_of(item, self.total(position)), frame.dates.text(item, frame.now)];
        let signs = [SortBy::Size, SortBy::Date];
        let facts = facts.into_iter().zip(signs).filter(|(text, _)| !text.is_empty());
        let facts = facts.map(|(text, by)| self.marked(line(), by, item, text, frame));
        self.option(row, name.clone(), frame, cx)
            .w(px(tile.width))
            .h(px(tile.height))
            .flex_none()
            .rounded(px(14.))
            .px(px(TILE_SIDE - FRAME))
            .gap(px(GAP))
            .child(
                div()
                    .w(px(picture))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .child(self.tile_picture(position, &tile, frame, window, cx)),
            )
            .child(
                div()
                    .w(px(room))
                    .flex_none()
                    .child(
                        div()
                            .text_size(px(self.tile_text()))
                            .font_weight(self.name_weight(position))
                            .child(self.name(position, name, room, frame, cx)),
                    )
                    .child(line().child(second))
                    .child(div().flex().gap(px(GAP)).overflow_hidden().children(facts)),
            )
            .children(self.git_mark(position, &frame.colors).map(|mark| mark.absolute().top(px(8.)).right(px(8.))))
    }
}
