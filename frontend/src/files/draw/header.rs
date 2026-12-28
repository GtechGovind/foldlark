//! The column names above the rows: sorting, and changing how wide a column is.

use backend_core::{items::SortBy, navigation::Place, settings::ViewAs};
use gpui::{
    ClickEvent, Context, CursorStyle, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Role, Stateful, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, px,
};

use crate::files::{
    FolderView,
    sizes::{GAP, ROW_ICON, SIDE},
};
use crate::ui::{icons::icon, text::t, theme::colors};

const HEIGHT: f32 = 28.;
/// Less than this and names cannot be told apart, so other columns make room. The icon is in it.
pub const NARROWEST_NAME: f32 = 200.;
const NARROWEST: f32 = 56.;
const WIDEST: f32 = 480.;
/// One press of Shift and an arrow key on a column name.
const KEY_STEP: f32 = 16.;
/// Where deleted items were. The Recycle Bin shows it instead of the type.
const ORIGIN: f32 = 230.;

/// Widths in pixels. The name takes what is left.
#[derive(Clone, Copy, Debug)]
pub struct Columns {
    pub date: f32,
    pub kind: f32,
    pub size: f32,
}

impl Default for Columns {
    fn default() -> Self {
        Self { date: 96., kind: 120., size: 72. }
    }
}

impl Columns {
    pub fn from_saved([date, kind, size]: [u16; 3]) -> Self {
        let [date, kind, size] = [date, kind, size].map(|width| f32::from(width).clamp(NARROWEST, WIDEST));
        Self { date, kind, size }
    }

    /// `None` when they are as wide as usual.
    pub fn to_save(self) -> Option<[u16; 3]> {
        let widths = |columns: Self| [columns.date, columns.kind, columns.size].map(|width| width.round() as u16);
        (widths(self) != widths(Self::default())).then(|| widths(self))
    }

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
    /// Rows in the Recycle Bin and in a split are clear without column names. They are sorted with the button above.
    pub(in crate::files) fn has_header(&self) -> bool {
        self.view_as == ViewAs::Rows && !self.is_split && self.place != Place::RecycleBin && !self.has_message()
    }

    pub(in crate::files) fn header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let columns = [
            (SortBy::Type, "files.column.type"),
            (SortBy::Date, "files.column.date"),
            (SortBy::Size, "files.column.size"),
        ];
        let columns: Vec<_> = columns
            .into_iter()
            .filter_map(|(by, name)| Some(self.column(by, name, Some(self.column_width(by)?), cx)))
            .collect();
        div()
            .id("columns")
            .role(Role::Row)
            .h(px(HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(GAP))
            .px(px(self.edge() + SIDE))
            .text_size(px(self.text - 1.))
            .font_weight(FontWeight(560.))
            .text_color(colors(cx).muted)
            .child(self.column(SortBy::Name, "files.column.name", None, cx).flex_1().pl(px(ROW_ICON + GAP)))
            .children(self.sum_title())
            .children(self.added_titles())
            .children(columns)
    }

    /// Without a width it takes what is left.
    fn column(&self, by: SortBy, name: &'static str, width: Option<f32>, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = colors(cx);
        let order = &self.look.order;
        let first = (order.by == by).then_some((order.descending, false));
        let second = order.then.filter(|then| then.by == by).map(|then| (then.descending, true));
        let sorted = first.or(second);
        let arrow = sorted.map(|(descending, is_second)| match (descending, is_second) {
            (true, false) => ("chevron-down", "files.sorted.down"),
            (false, false) => ("chevron-up", "files.sorted.up"),
            (true, true) => ("chevron-down", "files.sorted.then_down"),
            (false, true) => ("chevron-up", "files.sorted.then_up"),
        });
        div()
            .id(name)
            .role(Role::ColumnHeader)
            .aria_label(t(name))
            .when_some(arrow, |column, (_, sorted)| column.aria_description(t(sorted)).text_color(colors.text))
            .relative()
            .h_full()
            .min_w_0()
            .flex()
            .flex_none()
            .items_center()
            .when_some(width, |column, width| column.w(px(width)))
            .when(by == SortBy::Size, |column| column.justify_end())
            .tab_index(0)
            .cursor_pointer()
            .hover(|column| column.text_color(colors.text))
            .focus_visible(|column| column.rounded(px(6.)).bg(colors.selected).text_color(colors.accent_text))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if event.modifiers().shift { this.sort_then_by(by, cx) } else { this.sort_by(by, cx) }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                if !event.keystroke.modifiers.shift {
                    return;
                }
                let step = match event.keystroke.key.as_str() {
                    "left" => -KEY_STEP,
                    "right" => KEY_STEP,
                    "enter" => {
                        this.sort_then_by(by, cx);
                        return cx.stop_propagation();
                    }
                    _ => return,
                };
                if let Some(width) = this.column_width(by) {
                    this.set_column(by, width + step, cx);
                    cx.stop_propagation();
                }
            }))
            .child(div().truncate().child(t(name)))
            .children(arrow.map(|(arrow, _)| icon(arrow, px(18.)).text_color(colors.text)))
            // The arrow alone would not say which column comes first.
            .when(sorted.is_some_and(|(_, is_second)| is_second), |column| {
                column.child(div().text_size(px(self.text - 3.)).child("2"))
            })
            .children(width.map(|width| {
                // It lies over the gap before the column, where people look for the edge.
                div()
                    .id("edge")
                    .absolute()
                    .left(px(-GAP))
                    .top_0()
                    .h_full()
                    .w(px(GAP))
                    .cursor(CursorStyle::ResizeLeftRight)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            this.pointer.resize = Some(Resize { column: by, from: event.position.x, width });
                            cx.stop_propagation();
                        }),
                    )
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        if event.click_count() == 2 {
                            this.fit_column(by, cx);
                        }
                        cx.stop_propagation();
                    }))
            }))
    }

    pub(in crate::files) fn resize_column(&mut self, to: Pixels, cx: &mut Context<Self>) {
        if let Some(Resize { column, from, width }) = self.pointer.resize {
            self.set_column(column, width + f32::from(from - to), cx);
        }
    }

    /// Changes the width of a column, but leaves room for the names.
    pub(in crate::files) fn set_column(&mut self, by: SortBy, width: f32, cx: &mut Context<Self>) {
        let Some(now) = self.column_width(by) else { return };
        let widest = (now + self.name_width() - NARROWEST_NAME).clamp(NARROWEST, WIDEST);
        if let Some(own) = self.columns.of(by) {
            *own = width.clamp(NARROWEST, widest);
            self.view_changes(cx);
        }
    }

    /// `None` for the name, for a column that has no room in a narrow pane, and where only names are shown.
    /// The type goes first.
    pub(in crate::files) fn column_width(&self, by: SortBy) -> Option<f32> {
        if self.view_as != ViewAs::Rows {
            return None;
        }
        let mut room = self.width - 2. * (self.edge() + SIDE) - NARROWEST_NAME;
        let Columns { date, kind, size } = self.columns;
        let kind = match self.place {
            Place::RecycleBin => Some(ORIGIN),
            _ => (!self.is_split).then_some(kind),
        };
        for (column, width) in [(SortBy::Date, Some(date)), (SortBy::Size, Some(size)), (SortBy::Type, kind)] {
            let Some(width) = width else { continue };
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

    /// What the other columns leave for the icon and the name.
    pub(in crate::files) fn name_width(&self) -> f32 {
        self.left_by_sums() - self.added_width()
    }

    /// The same without the columns of add-ons, which come last.
    pub(super) fn left_by_sums(&self) -> f32 {
        self.left_by_columns() - self.sum_width().map_or(0., |width| width + GAP)
    }

    /// The same without the checksums, which only get room that is left.
    pub(super) fn left_by_columns(&self) -> f32 {
        let others = [SortBy::Date, SortBy::Size, SortBy::Type].into_iter().filter_map(|by| self.column_width(by));
        self.width - 2. * (self.edge() + SIDE) - others.map(|width| width + GAP).sum::<f32>()
    }
}
