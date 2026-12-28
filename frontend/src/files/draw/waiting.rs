//! What moves while a folder is being read: placeholders, the thin line, and a way to stop a slow place.
//!
//! Nothing here is drawn once the folder is there, so an open folder draws no frames by itself.

use std::time::Duration;

use backend_core::{items::SortBy, settings::ViewAs};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Role, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, relative,
};

use crate::files::{
    FolderView,
    draw::states::State,
    sizes::{BETWEEN, GAP, ROW_ICON, SIDE, TILE_SIDE},
};
use crate::ui::{
    controls::{quiet, text_button},
    motion,
    text::{t, t_with},
    theme::colors,
};

/// Seconds until a place counts as slow and can be stopped.
const SLOW: u64 = 5;
/// How long the name is in each placeholder, in parts of its column.
const NAMES: [f32; 9] = [0.46, 0.3, 0.38, 0.55, 0.33, 0.42, 0.5, 0.46, 0.3];
/// Rows of icons that are drawn as placeholders.
const ICON_ROWS: usize = 3;
const RISE: Duration = Duration::from_millis(180);

impl FolderView {
    /// Seconds since the placeholders came. `None` when there are none.
    fn waited(&self) -> Option<u64> {
        if let State::Loading { waited } = self.state { waited } else { None }
    }

    pub(in crate::files) fn is_slow(&self) -> bool {
        !self.is_patient && self.waited().is_some_and(|waited| waited >= SLOW)
    }

    /// Placeholders below the items that are here already.
    pub(in crate::files) fn waiting_rows(&self) -> usize {
        match (self.waited(), self.is_grid()) {
            (None, _) => 0,
            _ if self.rows.is_last_known => 0,
            (Some(_), false) => NAMES.len(),
            (Some(_), true) => ICON_ROWS,
        }
    }

    pub(in crate::files) fn waiting_row(&self, at: usize, cx: &App) -> AnyElement {
        let color = colors(cx).line;
        let bar = |width: f32| div().w(px(width)).h(px(11.)).rounded(px(6.)).bg(color);
        if let Some(tile) = self.grid() {
            let is_beside = self.view_as == ViewAs::Tiles;
            let (width, height) = tile.thumbnail;
            let tiles = (0..self.in_a_row()).map(|_| {
                div()
                    .w(px(tile.width))
                    .h(px(tile.height))
                    .flex_none()
                    .flex()
                    .map(|place| if is_beside { place.px(px(TILE_SIDE)) } else { place.pt(px(14.)).flex_col() })
                    .items_center()
                    .gap(px(17.))
                    .child(div().w(px(width)).h(px(height)).rounded(px(8.)).bg(quiet(cx)))
                    .child(bar(width * 0.6).bg(quiet(cx)))
            });
            // It hangs over the lines below it, as the icons do.
            let row = div().relative().w_full().h(px(self.line_height()));
            let tiles = div().absolute().left_0().top_0().flex().gap(px(BETWEEN)).children(tiles);
            return row.child(motion::waiting(tiles, ("waiting", at))).into_any_element();
        }
        let name = NAMES[at % NAMES.len()];
        let cell = |by, width| {
            self.column_width(by).map(|column| {
                div()
                    .w(px(column))
                    .flex_none()
                    .flex()
                    .when(by == SortBy::Size, |cell| cell.justify_end())
                    .child(bar(width))
            })
        };
        let row = div()
            .w_full()
            .h(px(self.line_height()))
            .flex()
            .items_center()
            .gap(px(GAP))
            .px(px(SIDE))
            .child(div().w(px(ROW_ICON)).flex_none().child(div().w(px(28.)).h(px(26.)).rounded(px(7.)).bg(color)))
            .child(div().flex_1().child(bar(0.).w(relative(name))))
            .children(cell(SortBy::Type, 70.))
            .children(cell(SortBy::Date, 44.))
            .children(cell(SortBy::Size, 44.));
        motion::waiting(row, ("waiting", at)).into_any_element()
    }

    /// Under the head of the sheet while more is coming.
    pub(in crate::files) fn moving_line(&self, cx: &App) -> Option<AnyElement> {
        self.waited()?;
        let colors = colors(cx);
        let way = Animation::new(Duration::from_millis(1300)).repeat().with_easing(gpui::ease_in_out);
        let bar = div().absolute().top_0().h_full().w(relative(0.3)).rounded(px(2.)).bg(colors.accent);
        // From just outside on the left to just outside on the right.
        let bar = bar.with_animation("moving-line", way, |bar, done| bar.left(relative(1.32 * done - 0.3)));
        let line = div()
            .id("loading")
            .role(Role::ProgressIndicator)
            .aria_label(t("files.opening"))
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(3.))
            .overflow_hidden()
            .bg(colors.line)
            .child(bar);
        Some(line.into_any_element())
    }

    /// The first rows after placeholders come up a little. Later ones and scrolled ones never move.
    pub(in crate::files) fn first_rise(&self, rows: AnyElement, cx: &App) -> AnyElement {
        if !self.rises {
            return rows;
        }
        let rise = Animation::new(motion::time(RISE, cx)).with_easing(motion::slower_at_the_end);
        div()
            .relative()
            .size_full()
            .child(rows)
            .with_animation(("rise", self.loads), rise, |rows, done| {
                rows.opacity(0.5 + done / 2.).top(px(6. * (1. - done)))
            })
            .into_any_element()
    }

    /// Instead of the placeholders when a place has not answered for a while.
    pub(in crate::files) fn slow_place(&self, cx: &mut Context<Self>) -> AnyElement {
        let text = t_with("files.slow", self.place_name());
        div()
            .id("message")
            .role(Role::Status)
            .aria_label(text.clone())
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(16.))
            .pb(px(80.))
            .child(motion::spinner(34., cx))
            .child(div().text_center().text_size(px(18.)).font_weight(FontWeight(660.)).child(text))
            .child(self.slow_buttons(cx))
            .into_any_element()
    }

    /// Below the rows when a place sent some and takes long for the rest.
    pub(in crate::files) fn slow_note(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.is_slow() || self.rows.items.is_empty() || self.rows.is_last_known {
            return None;
        }
        let note = div()
            .id("slow")
            .role(Role::Status)
            .aria_label(t("files.slow.more"))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(self.edge() + SIDE))
            .py(px(10.))
            .child(div().flex_1().min_w_0().truncate().text_color(colors(cx).muted).child(t("files.slow.more")))
            .child(self.slow_buttons(cx));
        Some(note.into_any_element())
    }

    pub(in crate::files) fn slow_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let stop = text_button("stop", t("files.slow.stop"), true, cx);
        let wait = text_button("wait", t("files.slow.wait"), false, cx);
        div().flex().gap(px(10.)).child(stop.on_click(cx.listener(|this, _, window, cx| this.stop(window, cx)))).child(
            wait.on_click(cx.listener(|this, _, window, cx| {
                this.is_patient = true;
                this.focus(window, cx);
                cx.notify();
            })),
        )
    }
}
