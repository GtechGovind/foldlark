//! How the shelf looks: its place in the sidebar, and the card that opens beside it.

use std::{ops::Range, path::Path};

use backend_core::{
    actions::Needs,
    items::{Held, ItemPath},
};
use gpui::{
    AnyElement, Context, Div, ExternalPaths, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Role, Stateful, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder, px, uniform_list,
};
use gpui_component::{Disableable, scroll::Scrollbar};

use super::{
    MainWindow,
    shelf::{ShelfWork, kept},
    sidebar::rows::{note, row_name, sign},
    spring::feels_files,
    words::blocked,
};
use crate::{
    files::{InnerDrag, drag_files, dropped_on_disk, kind_icon, words::Kind},
    ui::{
        controls::{icon_button, text_button},
        text::{number, t, t_with},
        theme::{colors, letters, shadow},
    },
};

const WIDTH: f32 = 340.;
/// About where its place is.
const CARD_TOP: f32 = 150.;
const ROW: f32 = 46.;
/// Rows in sight. More of them scroll.
const MOST_ROWS: usize = 6;
/// The pointer moves this far before a press becomes a drag.
const DRAG_FROM: f32 = 5.;

impl MainWindow {
    /// Its place below the Recycle Bin. `None` while there is nothing on it and no files are dragged over the window.
    pub(super) fn shelf_place(&self, is_small: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        // A page of `tools` hides the files, and nothing may happen to them unseen.
        let count = kept(cx).map_or(0, |basket| basket.all().len());
        if self.cover().is_some() || count == 0 && !self.spring.has_files {
            return None;
        }
        let name = t(if count == 0 { "window.shelf.drop" } else { "window.shelf" });
        let label = if count == 0 { name.into() } else { title(count) };
        let place = if is_small {
            self.rail_button("shelf", label, self.shelf.is_open, cx)
        } else {
            self.row("shelf", label.clone().into(), label.into(), self.shelf.is_open, cx)
                .child(sign("shelf", self.shelf.is_open, cx))
                .child(row_name(name.into()))
                .children((count > 0).then(|| note(number(count).into(), cx)))
        };
        let place = place
            .debug_selector(|| "shelf".into())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, _| {
                    this.shelf.press = Some((event.position, None));
                }),
            )
            .on_click(cx.listener(|this, _, window, cx| this.toggle_shelf(window, cx)));
        Some(takes_files(place, cx).into_any_element())
    }

    /// The open shelf, beside its place.
    pub(super) fn shelf_card(&self, left: Pixels, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let count = kept(cx).map_or(0, |basket| basket.all().len());
        if self.cover().is_some() || count == 0 || !self.shelf.is_open {
            return None;
        }
        let card = self
            .shelf_files(count, window, cx)
            .debug_selector(|| "shelf-card".into())
            .occlude()
            .absolute()
            .left(left)
            .top(px(CARD_TOP))
            .rounded(px(16.))
            .border_2()
            .border_color(gpui::transparent_black())
            .bg(colors(cx).panel)
            .shadow(shadow(true, cx));
        Some(takes_files(card, cx).into_any_element())
    }

    fn shelf_files(&self, count: usize, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let nowhere = self.shelf_target().is_none();
        let gone = kept(cx).map_or(0, |basket| basket.gone());
        let title = title(count);
        let focused = colors(cx).accent_text;
        let rows = cx.processor(|this, rows: Range<usize>, _, cx| {
            rows.filter_map(|at| this.shelf_row(at, cx)).collect::<Vec<_>>()
        });
        let work = |id, label, work, is_main, cx: &mut Context<Self>| {
            text_button(id, t(label), is_main, cx)
                .disabled(nowhere || gone == count)
                .on_click(cx.listener(move |this, _, window, cx| this.use_shelf(work, window, cx)))
        };
        let (copy, moving) = (
            work("shelf-copy", "window.shelf.copy", ShelfWork::Copy, true, cx),
            work("shelf-move", "window.shelf.move", ShelfWork::Move, false, cx),
        );
        let more = icon_button("shelf-more", "more", t("window.shelf.more"))
            .on_click(cx.listener(|this, _, window, cx| this.shelf_menu(window.mouse_position(), window, cx)));
        let close = icon_button("shelf-close", "close", t("window.shelf.close"))
            .on_click(cx.listener(|this, _, window, cx| this.close_shelf(window, cx)));
        div()
            .id("shelf")
            .role(Role::Dialog)
            .aria_label(title.clone())
            .track_focus(&self.shelf.focus)
            .when(window.last_input_was_keyboard(), |card| card.focus(move |style| style.border_color(focused)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.close_shelf(window, cx);
                }
            }))
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(48.))
                    .pl(px(16.))
                    .pr(px(8.))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .font_weight(FontWeight(660.))
                            .child(title)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, event: &MouseDownEvent, _, _| {
                                    this.shelf.press = Some((event.position, None));
                                }),
                            ),
                    )
                    .child(more)
                    .child(close),
            )
            .child(
                div()
                    .id("shelf-list")
                    .role(Role::List)
                    .aria_label(t("window.shelf"))
                    .aria_size_of_set(count)
                    .relative()
                    .px(px(8.))
                    .h(px(ROW * count.min(MOST_ROWS) as f32))
                    .child(uniform_list("shelf-rows", count, rows).track_scroll(&self.shelf.scroll).size_full())
                    .child(Scrollbar::vertical(&self.shelf.scroll)),
            )
            .child(div().flex().gap(px(8.)).p(px(12.)).child(copy).child(moving))
    }

    fn shelf_row(&self, at: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        // The list can be a frame ahead of the shelf.
        let (path, held) = kept(cx)?.all().get(at)?.clone();
        let colors = colors(cx);
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
        let is_gone = held == Held::Gone;
        let place = match (is_gone, path.parent()) {
            (true, _) => t("window.shelf.gone").to_owned(),
            (false, folder) => folder.unwrap_or(Path::new("")).to_string_lossy().into_owned(),
        };
        let kind = match held {
            Held::Folder => Kind::Folder,
            _ => Kind::of_ending(path.extension().and_then(|ending| ending.to_str()).unwrap_or("")),
        };
        let (pressed, removed): (ItemPath, ItemPath) = (path.clone(), path);
        let row = div()
            .id(("shelf-row", at))
            .role(Role::ListItem)
            .aria_label(format!("{name}, {place}"))
            .w_full()
            .h(px(ROW))
            .flex()
            .items_center()
            .gap(px(11.))
            .pl(px(8.))
            .rounded(px(11.))
            .hover(|row| row.bg(colors.raised))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                    this.shelf.press = Some((event.position, Some(pressed.clone())));
                }),
            )
            .child(div().flex_none().child(kind_icon(kind, 26., cx)))
            .child(
                div().flex_1().min_w_0().child(div().truncate().child(name.clone())).child(
                    div()
                        .truncate()
                        .text_ellipsis_start()
                        .text_size(letters(12., cx))
                        .text_color(if is_gone { colors.danger } else { colors.muted })
                        .child(place),
                ),
            )
            .child(
                icon_button(("shelf-remove", at), "close", t_with("window.shelf.remove", &name))
                    .size(px(30.))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.take_off_shelf(std::slice::from_ref(&removed), window, cx);
                    })),
            );
        Some(row.into_any_element())
    }

    /// Windows does not know of these files, so they are not dropped like others.
    fn let_go_on_shelf(&mut self, _: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.shelf.press = None;
        let Some(drag) = cx.try_global::<InnerDrag>() else { return };
        if drag.is_packed {
            return self.tell(blocked(Needs::OnDisk), window, cx);
        }
        let files = drag.files.clone();
        self.put_on_shelf(files, window, cx);
    }

    fn drag_from_shelf(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((from, _)) = &self.shelf.press else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.shelf.press = None;
            return;
        }
        let moved = event.position - *from;
        if f32::from(moved.x).hypot(f32::from(moved.y)) < DRAG_FROM {
            return;
        }
        let Some((_, item)) = self.shelf.press.take() else { return };
        let is_there = |(path, held): &(ItemPath, Held)| {
            (*held != Held::Gone && item.as_ref().is_none_or(|item| item == path)).then(|| path.clone())
        };
        let files: Vec<ItemPath> = kept(cx).into_iter().flat_map(|basket| basket.all()).filter_map(is_there).collect();
        if !files.is_empty() {
            drag_files(files, self.run.clone(), window, cx);
        }
    }
}

fn title(count: usize) -> String {
    if count == 1 { t("window.shelf.one").into() } else { t_with("window.shelf.count", number(count)) }
}

/// Files let go over the element are put on the shelf, and pressed ones are dragged off it.
fn takes_files(element: Stateful<Div>, cx: &mut Context<MainWindow>) -> Stateful<Div> {
    let accent = colors(cx).accent;
    let element = element.drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(accent));
    feels_files(element, |spring| spring.is_over_shelf = true, cx)
        .on_drop(cx.listener(|this, files: &ExternalPaths, window, cx| {
            cx.stop_propagation();
            match dropped_on_disk(files, cx) {
                Some(files) => this.put_on_shelf(files, window, cx),
                None => this.tell(blocked(Needs::OnDisk), window, cx),
            }
        }))
        .on_mouse_move(cx.listener(MainWindow::drag_from_shelf))
        .on_mouse_up(MouseButton::Left, cx.listener(MainWindow::let_go_on_shelf))
        .on_mouse_up(MouseButton::Right, cx.listener(MainWindow::let_go_on_shelf))
}
