//! The column names above the rows: sorting, and changing how wide a column is.

use backend_core::{items::SortBy, navigation::Place};
use gpui::{
    Context, CursorStyle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement,
    Pixels, Role, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use super::{FolderView, items::PAD};
use crate::ui::{icons::icon, text::t, theme::colors};

pub const HEIGHT: f32 = 34.;
/// The empty edge on both sides of a row.
pub const SIDE: f32 = 10.;
pub const GAP: f32 = 12.;
/// Less than this and names cannot be told apart, so other columns make room.
const NARROWEST_NAME: f32 = 140.;
const NARROWEST: f32 = 56.;
const WIDEST: f32 = 480.;
/// One press of Shift and an arrow key on a column name.
const KEY_STEP: f32 = 16.;

/// Widths in pixels. The name takes what is left.
#[derive(Clone, Copy, Debug)]
pub struct Columns {
    pub date: f32,
    pub kind: f32,
    pub size: f32,
}

impl Default for Columns {
    fn default() -> Self {
        Self { date: 108., kind: 130., size: 76. }
    }
}

impl Columns {
    pub fn of(&mut self, column: SortBy) -> Option<&mut f32> {
        match column {
            SortBy::Name => None,
            SortBy::Date => Some(&mut self.date),
            SortBy::Type => Some(&mut self.kind),
            SortBy::Size => Some(&mut self.size),
        }
    }
}

/// A column being made wider or narrower with the mouse.
pub struct Resize {
    column: SortBy,
    from: Pixels,
    width: f32,
}

impl FolderView {
    pub(super) fn header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let in_bin = self.place == Place::RecycleBin;
        div()
            .id("columns")
            .role(Role::Row)
            .h(px(HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(GAP))
            .px(px(PAD + SIDE))
            .border_b_1()
            .border_color(colors.line)
            .text_size(px(12.5))
            .text_color(colors.muted)
            .child(self.column(SortBy::Name, "files.column.name", cx).flex_1())
            .children(self.column_width(SortBy::Date).map(|_| {
                self.column(SortBy::Date, if in_bin { "files.column.deleted" } else { "files.column.date" }, cx)
            }))
            .children(self.column_width(SortBy::Type).map(|_| {
                self.column(SortBy::Type, if in_bin { "files.column.original" } else { "files.column.type" }, cx)
            }))
            .children(self.column_width(SortBy::Size).map(|_| self.column(SortBy::Size, "files.column.size", cx)))
    }

    fn column(&self, by: SortBy, name: &'static str, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let colors = colors(cx);
        // The engine cannot sort by where an item was.
        let in_bin = self.place == Place::RecycleBin;
        let width = self.column_width(by);
        let arrow = (self.look.order.by == by).then_some(if self.look.order.descending {
            ("chevron-down", "files.sorted.down")
        } else {
            ("chevron-up", "files.sorted.up")
        });
        div()
            .id(name)
            .role(Role::ColumnHeader)
            .aria_label(t(name))
            .when_some(arrow, |column, (_, sorted)| column.aria_description(t(sorted)))
            .relative()
            .h_full()
            .min_w_0()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .when_some(width, |column, width| column.w(px(width)))
            .when(by == SortBy::Size, |column| column.justify_end())
            .tab_index(0)
            .cursor_pointer()
            .hover(|column| column.text_color(colors.text))
            .focus_visible(|column| column.border_1().border_color(colors.accent_text))
            .when(!(in_bin && by == SortBy::Type), |column| {
                column.on_click(cx.listener(move |this, _, _, cx| this.sort_by(by, cx)))
            })
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let step = match event.keystroke.key.as_str() {
                    "left" => -KEY_STEP,
                    "right" => KEY_STEP,
                    _ => return,
                };
                if event.keystroke.modifiers.shift
                    && let Some(width) = this.column_width(by)
                {
                    this.set_column(by, width + step, cx);
                    cx.stop_propagation();
                }
            }))
            .child(div().truncate().child(t(name)))
            .children(arrow.map(|(arrow, _)| icon(arrow, px(12.)).text_color(colors.muted)))
            .children(width.map(|width| {
                // It lies over the gap before the column, where people look for the edge.
                div()
                    .id("edge")
                    .absolute()
                    .left(px(-12.))
                    .top_0()
                    .h_full()
                    .w(px(12.))
                    .cursor(CursorStyle::ResizeLeftRight)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            this.pointer.resize = Some(Resize { column: by, from: event.position.x, width });
                            cx.stop_propagation();
                        }),
                    )
                    .on_click(|_, _, cx| cx.stop_propagation())
            }))
    }

    /// The same column again turns the order around. Dates and sizes start with the newest and largest.
    pub(super) fn sort_by(&mut self, by: SortBy, cx: &mut Context<Self>) {
        let order = &mut self.look.order;
        order.descending = if order.by == by { !order.descending } else { matches!(by, SortBy::Date | SortBy::Size) };
        order.by = by;
        self.look_again(cx);
    }

    pub(super) fn resize_column(&mut self, to: Pixels, cx: &mut Context<Self>) {
        if let Some(Resize { column, from, width }) = self.pointer.resize {
            self.set_column(column, width + f32::from(from - to), cx);
        }
    }

    /// Changes the width of a column, but leaves room for the names.
    pub(super) fn set_column(&mut self, by: SortBy, width: f32, cx: &mut Context<Self>) {
        let Some(now) = self.column_width(by) else { return };
        let widest = (now + self.name_width() - NARROWEST_NAME).clamp(NARROWEST, WIDEST);
        if let Some(own) = self.columns.of(by) {
            *own = width.clamp(NARROWEST, widest);
            cx.notify();
        }
    }

    /// `None` for the name, and for a column that has no room in a narrow pane. The type goes first.
    pub(super) fn column_width(&self, by: SortBy) -> Option<f32> {
        let mut room = self.width - 2. * (PAD + SIDE) - NARROWEST_NAME;
        let Columns { date, kind, size } = self.columns;
        for (column, width) in [(SortBy::Date, date), (SortBy::Size, size), (SortBy::Type, kind)] {
            room -= width + GAP;
            if room < 0. {
                return None;
            }
            if column == by {
                return Some(width);
            }
        }
        None
    }

    /// What the other columns leave for the name.
    pub(super) fn name_width(&self) -> f32 {
        let others = [SortBy::Date, SortBy::Size, SortBy::Type].into_iter().filter_map(|by| self.column_width(by));
        self.width - 2. * (PAD + SIDE) - others.map(|width| width + GAP).sum::<f32>()
    }
}
