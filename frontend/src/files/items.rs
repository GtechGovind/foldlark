//! Draws the items on screen, as rows or as icons.

use std::{ops::Range, time::SystemTime};

use backend_core::{items::SortBy, navigation::Place};
use gpui::{
    AccessibleAction, AnyElement, Context, Div, ExternalPaths, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, StyledImage, Window, canvas, div, img,
    prelude::FluentBuilder, px, uniform_list,
};
use gpui_component::scroll::Scrollbar;

use super::{
    FolderView,
    header::{GAP, SIDE},
    lines::Line,
    pictures::{ROW_ICON, picture_name},
    words::{Kind, age, date, size_of, type_of},
};
use crate::ui::{
    icons,
    text::{number, t},
    theme::{MONO, colors},
};

pub const ROW: f32 = 36.;
/// Around the rows.
pub const PAD: f32 = 6.;

impl FolderView {
    pub(super) fn list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let rows = uniform_list(
            "rows",
            self.line_count(),
            cx.processor(|this, lines: Range<usize>, window, cx| {
                let first = this.rows_from(lines.start).start;
                let last = lines.end.checked_sub(1).map_or(0, |last| this.rows_from(last).end);
                this.drawn(first..last.max(first), window, cx);
                let focused =
                    this.focus.is_focused(window).then(|| this.selection.focused_row(&this.rows.visible)).flatten();
                lines.map(|line| this.draw_line(line, focused, window, cx)).collect()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full()
        .p(px(PAD));
        let view = cx.entity();
        let place = match &self.place {
            Place::Folder(folder) => folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned(),
            _ => t("files.bin").to_owned(),
        };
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
                None => rows.into_any_element(),
            })
            .child(
                // The mouse may leave the list while it draws a box or drags files.
                canvas(
                    {
                        let view = view.clone();
                        move |bounds, _, cx| {
                            let width = f32::from(bounds.size.width);
                            if view.read(cx).width != width {
                                cx.defer(move |cx| {
                                    view.update(cx, |this, cx| {
                                        this.set_width(width);
                                        cx.notify();
                                    });
                                });
                            }
                        }
                    },
                    move |_, (), window, _| Self::follow_mouse(&view, window),
                )
                .absolute()
                .size_full(),
            )
            .children(self.box_bounds().map(|bounds| {
                div()
                    .absolute()
                    .left(bounds.origin.x)
                    .top(bounds.origin.y)
                    .w(bounds.size.width)
                    .h(bounds.size.height)
                    .border_1()
                    .border_color(colors.accent)
                    .bg(colors.selected)
            }))
            .child(Scrollbar::vertical(&self.scroll))
            // Always there, so the rows do not move when the keyboard comes in.
            .border_1()
            .border_color(gpui::transparent_black())
            // The row with the keyboard has its own frame, so one around the list would only be loud.
            .when(self.selection.focused_row(&self.rows.visible).is_none(), |list| {
                list.focus_visible(|list| list.border_color(colors.accent_text))
            })
    }

    fn draw_line(&self, at: usize, focused: Option<usize>, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let tiles = match self.line(at) {
            Some(Line::Items(rows)) if self.icons.is_none() => {
                return self.row(rows.start, focused, window, cx).into_any_element();
            }
            Some(Line::Items(rows)) => rows,
            Some(Line::Title(group)) => {
                return self.group_title(group, cx).h(px(ROW)).items_end().pb(px(6.)).into_any_element();
            }
            None => return div().into_any_element(),
        };
        let title = self.group_beside(at).map(|group| self.group_title(group, cx).pt(px(14.)));
        div()
            .w_full()
            .h(px(self.row_height()))
            .flex()
            .when(self.gutter() > 0., |line| line.child(div().w(px(self.gutter())).flex_none().children(title)))
            .children(tiles.map(|row| self.tile(row, focused, window, cx)).collect::<Vec<_>>())
            .into_any_element()
    }

    /// Such as "Yesterday 12".
    fn group_title(&self, group: usize, cx: &Context<Self>) -> Div {
        let colors = colors(cx);
        let Some(group) = self.rows.groups.get(group) else { return div() };
        let name = SharedString::from(age(group.age));
        div()
            .flex()
            .gap(px(8.))
            .px(px(SIDE))
            .text_size(px(12.5))
            .child(
                div()
                    .id("group")
                    .role(Role::Heading)
                    .aria_label(name.clone())
                    .truncate()
                    .font_weight(gpui::FontWeight(600.))
                    .child(name),
            )
            .child(div().text_color(colors.muted).child(number(group.items)))
    }

    fn row(&self, row: usize, focused: Option<usize>, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = colors(cx);
        let position = self.rows.visible[row];
        let item = &self.rows.items[position];
        let shown = date(item.modified, SystemTime::now(), self.clock_offset);
        let quiet = |width: f32| div().w(px(width)).flex_none().truncate().text_size(px(13.)).text_color(colors.muted);
        let kind = match self.rows.bin.get(position) {
            Some(place) => place.original.parent().map(|folder| folder.display().to_string()).unwrap_or_default(),
            None => type_of(item),
        };
        self.option(row, focused, window, cx)
            .w_full()
            .h(px(ROW))
            .gap(px(GAP))
            .px(px(SIDE))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(11.))
                    .child(self.picture(position, ROW_ICON, cx))
                    .child(self.name(position, cx)),
            )
            .children(self.column_width(SortBy::Date).map(|width| quiet(width).child(shown)))
            .children(self.column_width(SortBy::Type).map(|width| quiet(width).child(kind)))
            .children(
                self.column_width(SortBy::Size)
                    .map(|width| quiet(width).text_right().text_size(px(12.5)).font_family(MONO).child(size_of(item))),
            )
    }

    fn tile(&self, row: usize, focused: Option<usize>, window: &Window, cx: &mut Context<Self>) -> Div {
        let position = self.rows.visible[row];
        let size = self.icons.unwrap_or(ROW_ICON);
        // The gap belongs to the tile, so a box can start between two of them.
        div().w(px(self.tile_width())).h_full().flex_none().p(px(4.)).child(
            self.option(row, focused, window, cx)
                .size_full()
                .flex_col()
                .justify_center()
                .gap(px(10.))
                .px(px(8.))
                .text_size(px(13.))
                .child(self.picture(position, size, cx))
                .child(div().w_full().h(px(20.)).flex().justify_center().text_center().child(self.name(position, cx))),
        )
    }

    /// What a row and a tile share: selection, the keyboard's place and a name for screen readers.
    fn option(&self, row: usize, focused: Option<usize>, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = colors(cx);
        let position = self.rows.visible[row];
        let is_selected = self.selection.is_selected(position);
        let has_keyboard = focused == Some(row);
        let is_target = self.is_drop_target(position);
        div()
            .id(("item", position))
            .role(Role::ListBoxOption)
            .aria_label(self.shown_name(position))
            .aria_selected(is_selected)
            .aria_position_in_set(row + 1)
            .when(has_keyboard, |item| item.aria_active_descendant())
            .on_a11y_action(AccessibleAction::Click, {
                let view = cx.entity();
                move |_, _, cx| {
                    view.update(cx, |this, cx| {
                        if let Some(row) = this.row_of(position) {
                            this.selection.click(&this.rows.visible, row);
                            this.selection_changed(cx);
                        }
                    });
                }
            })
            .flex()
            .items_center()
            .rounded(px(7.))
            .border_1()
            .border_color(gpui::transparent_black())
            .map(|item| if is_selected { item.bg(colors.selected) } else { item.hover(|item| item.bg(colors.raised)) })
            .when(is_target, |item| item.bg(colors.selected).border_color(colors.accent))
            .when(has_keyboard && window.last_input_was_keyboard(), |item| item.border_color(colors.accent_text))
    }

    fn name(&self, position: usize, cx: &mut Context<Self>) -> AnyElement {
        match self.rename_box(position, cx) {
            Some(renaming) => renaming,
            None => div().min_w_0().truncate().child(self.shown_name(position)).into_any_element(),
        }
    }

    fn shown_name(&self, position: usize) -> SharedString {
        SharedString::new(self.rows.items[position].shown_name(self.endings))
    }

    fn picture(&self, position: usize, size: f32, cx: &Context<Self>) -> AnyElement {
        let item = &self.rows.items[position];
        let kind = Kind::of(item);
        // Hidden files look paler, as in File Explorer.
        let opacity = if item.hidden { 0.5 } else { 1. };
        let picture = match self.pictures.get(picture_name(&self.rows, position)) {
            Some(image) => img(image).size(px(size)).object_fit(gpui::ObjectFit::ScaleDown).into_any_element(),
            None if kind == Kind::Folder => icons::folder(px(size), cx).into_any_element(),
            None => icons::file(kind.color(&colors(cx)), px(size)).into_any_element(),
        };
        let cloud = item.cloud_only.then(|| {
            icons::icon("cloud", px((size / 3.).clamp(11., 24.)))
                .absolute()
                .bottom_0()
                .right_0()
                .text_color(colors(cx).muted)
        });
        div().relative().flex_none().size(px(size)).opacity(opacity).child(picture).children(cloud).into_any_element()
    }
}
