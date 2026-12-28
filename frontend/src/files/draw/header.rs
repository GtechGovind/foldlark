//! The column names above the rows: sorting, and changing how wide a column is, where it is and whether it shows.

use backend_core::{
    items::SortBy,
    navigation::Place,
    settings::{ColumnId, ViewAs},
};
use gpui::{
    AppContext, ClickEvent, Context, CursorStyle, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Render, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, point, prelude::FluentBuilder, px,
};

use crate::files::{
    FolderView,
    draw::columns::column_label,
    sizes::{GAP, ROW_ICON, SIDE},
};
use crate::menus;
use crate::ui::{
    icons::icon,
    text::t,
    theme::{colors, small_shadow},
    touch,
};

const HEIGHT: f32 = 28.;
/// One press of Shift and an arrow key on a column name.
const KEY_STEP: f32 = 16.;

/// A column being made wider or narrower with the mouse.
pub struct Resize {
    column: ColumnId,
    from: Pixels,
    width: f32,
}

/// A column on its way to another place, as it is drawn at the pointer.
#[derive(Clone)]
struct Dragged(ColumnId, SharedString);

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        div()
            .px(px(14.))
            .py(px(7.))
            .rounded(px(11.))
            .bg(colors.panel)
            .shadow(small_shadow(cx))
            .text_color(colors.text)
            .font_weight(FontWeight(560.))
            .child(self.1.clone())
    }
}

impl FolderView {
    /// Rows in the Recycle Bin and in a split are clear without column names. They are sorted with the button above.
    pub(in crate::files) fn has_header(&self) -> bool {
        self.view_as == ViewAs::Rows && !self.is_split && self.place != Place::RecycleBin && !self.has_message()
    }

    pub(in crate::files) fn header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown: Vec<_> = self.columns_shown().map(|(id, width)| (id.clone(), width)).collect();
        let columns: Vec<_> = shown.into_iter().map(|(id, width)| self.column(id, width, cx)).collect();
        let name =
            self.sorting(self.title("files.column.name".into(), t("files.column.name").into(), cx), SortBy::Name, cx);
        div()
            .id("columns")
            .role(Role::Row)
            .h(px(touch::target(HEIGHT)))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(GAP))
            .px(px(self.edge() + SIDE))
            .text_size(px(self.text - 1.))
            .font_weight(FontWeight(560.))
            .text_color(colors(cx).muted)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, window, cx| this.column_menu(event.position, window, cx)),
            )
            .child(name.flex_1().pl(px(ROW_ICON + GAP)))
            .children(self.added_titles())
            .children(columns)
    }

    /// What all column names share. Without a width it takes what is left.
    fn title(&self, id: SharedString, name: SharedString, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = colors(cx);
        div()
            .id(id)
            .role(Role::ColumnHeader)
            .aria_label(name.clone())
            .relative()
            .h_full()
            .min_w_0()
            .flex()
            .flex_none()
            .items_center()
            .tab_index(0)
            .hover(|column| column.text_color(colors.text))
            .focus_visible(|column| column.rounded(px(6.)).bg(colors.selected).text_color(colors.accent_text))
            .child(div().truncate().child(name))
    }

    /// Lets a click sort by this column, and shows whether the folder is.
    fn sorting(&self, title: Stateful<Div>, by: SortBy, cx: &mut Context<Self>) -> Stateful<Div> {
        let color = colors(cx).text;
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
        title
            .when_some(arrow, |column, (_, sorted)| column.aria_description(t(sorted)).text_color(color))
            .cursor_pointer()
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if event.modifiers().shift { this.sort_then_by(by, cx) } else { this.sort_by(by, cx) }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.modifiers.shift && event.keystroke.key == "enter" {
                    this.sort_then_by(by, cx);
                    cx.stop_propagation();
                }
            }))
            .children(arrow.map(|(arrow, _)| icon(arrow, px(18.)).text_color(color)))
            // The arrow alone would not say which column comes first.
            .when(sorted.is_some_and(|(_, is_second)| is_second), |column| {
                column.child(div().text_size(px(self.text - 3.)).child("2"))
            })
    }

    fn column(&self, id: ColumnId, width: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let name = match id {
            ColumnId::Type if self.place.is_gathered() => t("files.column.folder").into(),
            _ => column_label(&id, cx),
        };
        let key = SharedString::from(format!("column-{}", String::from(id.clone())));
        let title = self.title(key.clone(), name.clone(), cx).debug_selector(move || key.to_string());
        let title = match id.sorts() {
            Some(by) => self.sorting(title, by, cx),
            None => title,
        };
        let (raised, here, by_key) = (colors(cx).raised, id.clone(), id.clone());
        title
            .w(px(width))
            .when(id == ColumnId::Size, |column| column.justify_end())
            .on_drag(Dragged(id.clone(), name), |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .drag_over::<Dragged>(move |style, _, _, _| style.rounded(px(6.)).bg(raised))
            .on_drop(cx.listener(move |this, dragged: &Dragged, _, cx| this.move_column(&dragged.0, &here, cx)))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                this.column_key(&by_key, event, window, cx);
            }))
            .child(self.edge_of(id, width, cx))
    }

    /// Shift and an arrow changes the width, and Ctrl and an arrow the place.
    fn column_key(&mut self, id: &ColumnId, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (keys, key) = (event.keystroke.modifiers, event.keystroke.key.as_str());
        let is_right = key == "right";
        match key {
            "left" | "right" if keys.shift => {
                let step = if is_right { KEY_STEP } else { -KEY_STEP };
                if let Some(width) = self.column_width(id) {
                    self.set_column(id, width + step, cx);
                }
            }
            "left" | "right" if keys.control => self.shift_column(id, is_right, cx),
            "menu" => self.column_menu(self.below_column(id), window, cx),
            "f10" if keys.shift => self.column_menu(self.below_column(id), window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Between this column and the one before it, where people look for the edge.
    fn edge_of(&self, id: ColumnId, width: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let fits = id.clone();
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
                    this.pointer.resize = Some(Resize { column: id.clone(), from: event.position.x, width });
                    cx.stop_propagation();
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    this.fit_column(&fits, cx);
                }
                cx.stop_propagation();
            }))
            .child(touch::draggable(div()))
    }

    pub(in crate::files) fn resize_column(&mut self, to: Pixels, cx: &mut Context<Self>) {
        if let Some(Resize { column, from, width }) = &self.pointer.resize {
            let (column, width) = (column.clone(), width + f32::from(*from - to));
            self.set_column(&column, width, cx);
        }
    }

    /// Where the list begins, under the start of this column.
    fn below_column(&self, id: &ColumnId) -> Point<Pixels> {
        let before = self.columns_shown().take_while(|(other, _)| *other != id).map(|(_, width)| width + GAP);
        let across = self.edge() + SIDE + self.left_by_columns() + before.sum::<f32>() + GAP;
        self.scroll.0.borrow().base_handle.bounds().origin + point(px(across), px(0.))
    }

    /// Shows and hides columns.
    fn column_menu(&self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        menus::open(menus::column_menu(&self.all_columns(cx)), position, self.run.clone(), window, cx);
    }
}
