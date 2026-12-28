//! What can be opened on the page: a card, an app, a line of the list and a drive.

use std::{cell::Cell, rc::Rc, sync::Arc};

use backend_core::items::ItemKind;
use gpui::{
    AnyElement, Bounds, Context, Div, ElementId, Entity, FontWeight, Image, IntoElement, MouseButton, ParentElement,
    SharedString, Stateful, Styled, div, img, prelude::*, px, relative,
};
use gpui_component::ElementExt;

use super::{
    AppCard, CARD_CORNERS, DriveRow, HomeView, Item,
    menu::{Target, opens_menu},
};
use crate::{
    app::Command,
    files::file_icon,
    preview::Cover,
    ui::{
        controls::{icon_button, pressable, quiet},
        icons::{self, icon},
        text::{t, t_with},
        theme::{colors, letters, shadow, sizes},
        touch,
    },
};

/// The part of the page that opens something, with its menu on a right-click or Shift+F10.
pub(super) fn press(
    id: impl Into<ElementId>,
    label: String,
    target: Target,
    cx: &Context<HomeView>,
    fill: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
) -> Stateful<Div> {
    let id = id.into();
    let (view, by_key, of_key) = (cx.entity(), cx.entity(), target.clone());
    let area = Rc::new(Cell::new(Bounds::default()));
    let drawn = area.clone();
    fill(pressable(id.clone(), label, cx).debug_selector(move || id.to_string()).min_w_0().cursor_pointer())
        .on_prepaint(move |bounds, _, _| drawn.set(bounds))
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            // Only the menu of the thing itself, not that of the page as well.
            cx.stop_propagation();
            target.open(&view, event.position, window, cx);
        })
        .on_key_down(move |event, window, cx| {
            if opens_menu(event) {
                cx.stop_propagation();
                of_key.open(&by_key, area.get().center(), window, cx);
            }
        })
}

pub(super) fn draw_card(
    item: &Rc<Item>,
    cover: &Entity<Cover>,
    place: usize,
    cx: &Context<HomeView>,
) -> impl IntoElement + use<> {
    let (colors, below) = (colors(cx), shadow(false, cx));
    let (path, kind) = (item.path.clone(), item.kind);
    let small = sizes(cx).text - 1.;
    let sheet = move |inset: f32, top: f32, corners: f32| {
        div().absolute().left(px(inset)).right(px(inset)).top(px(top)).rounded(px(corners))
    };
    let pile = div()
        .relative()
        .h(px(170.))
        .child(sheet(20., 0., 12.).h(px(60.)).bg(colors.behind[0]))
        .child(sheet(10., 9., 13.).h(px(60.)).bg(quiet(cx)).shadow(below.clone()))
        .child(sheet(0., 19., CARD_CORNERS).bottom_0().bg(colors.panel).shadow(below).child(cover.clone()));
    let label = format!("{}, {}, {}", item.name, item.reason, item.place);
    press(("home-card", place), label, Target::Item(item.clone()), cx, |card| {
        card.flex_col()
            .items_stretch()
            .w_full()
            .rounded(px(CARD_CORNERS))
            .child(pile)
            .child(
                div()
                    .pt(px(12.))
                    .truncate()
                    .text_size(px(sizes(cx).text + 1.))
                    .font_weight(FontWeight(640.))
                    .child(item.name.clone()),
            )
            .child(div().truncate().text_size(px(small)).text_color(colors.muted).child(item.line.clone()))
            .on_click(cx.listener(move |view, event, window, cx| view.click(&path, kind, event, window, cx)))
    })
}

pub(super) fn draw_app(
    app: &Rc<AppCard>,
    icon: Option<Arc<Image>>,
    place: usize,
    cx: &Context<HomeView>,
) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let picture: AnyElement = match icon {
        Some(icon) => img(icon).size(px(40.)).flex_none().into_any_element(),
        None => div()
            .size(px(40.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .bg(quiet(cx))
            .text_size(letters(17., cx))
            .font_weight(FontWeight(660.))
            .child(app.letter.clone())
            .into_any_element(),
    };
    let id = app.id.clone();
    press(("home-app", place), format!("{}, {}", app.name, app.reason), Target::App(app.clone()), cx, |line| {
        line.w_full()
            .gap(px(12.))
            .rounded(px(10.))
            .child(picture)
            .child(div().min_w_0().child(div().truncate().font_weight(FontWeight(600.)).child(app.name.clone())).child(
                div().truncate().text_size(px(sizes(cx).text - 1.5)).text_color(colors.muted).child(app.reason.clone()),
            ))
            .on_click(cx.listener(move |view, _, window, cx| view.send(Command::StartApp(id.clone()), window, cx)))
    })
}

pub(super) fn draw_row(
    id: &'static str,
    item: &Rc<Item>,
    place: usize,
    cx: &Context<HomeView>,
) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let (path, kind) = (item.path.clone(), item.kind);
    let sign = match kind {
        ItemKind::Folder => icons::folder(px(30.), cx).into_any_element(),
        ItemKind::File => file_icon(&item.path, 30., cx),
    };
    let label = format!("{}, {}, {}, {}", item.name, item.reason, item.place, item.when);
    let muted = |text: &SharedString| div().text_color(colors.muted).child(text.clone());
    press((id, place), label, Target::Item(item.clone()), cx, |row| {
        row.h(px(touch::target(44.)))
            .w_full()
            .gap(px(14.))
            .rounded(px(10.))
            .hover(move |row| row.bg(colors.raised))
            .child(sign)
            .child(
                div()
                    .flex_basis(px(290.))
                    .min_w(px(80.))
                    .truncate()
                    .font_weight(FontWeight(540.))
                    .child(item.name.clone()),
            )
            .child(muted(&item.about).flex_1().min_w_0().truncate())
            .child(muted(&item.when).flex_none())
            .on_click(cx.listener(move |view, event, window, cx| view.click(&path, kind, event, window, cx)))
    })
}

pub(super) fn draw_drive(
    view: &HomeView,
    row: &DriveRow,
    place: usize,
    cx: &Context<HomeView>,
) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let (hint, can_eject) = view.care_of(row);
    let hint = hint.map(t);
    let label = [Some(row.name.as_ref()), Some(row.space.as_ref()), hint].into_iter().flatten().collect::<Vec<_>>();
    let (label, ejected) = (label.join(", "), row.drive.root.clone());
    let eject = can_eject.then(|| {
        icon_button(("home-eject", place), "eject", t_with("home.drive.eject", &row.name))
            .on_click(cx.listener(move |view, _, window, cx| view.send(Command::Eject(ejected.clone()), window, cx)))
    });
    let root = row.drive.root.clone();
    let sign = if row.is_usb { "usb" } else { "drive" };
    let card =
        pressable(("home-drive", place), label, cx)
            .debug_selector(|| format!("home-drive-{place}"))
            .w_full()
            .gap(px(16.))
            .p(px(18.))
            // Room for the button above it.
            .when(can_eject, |card| card.pr(px(60.)))
            .rounded(px(14.))
            .cursor_pointer()
            .bg(quiet(cx))
            .child(icon(sign, px(28.)).text_color(colors.text))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight(620.)).child(row.name.clone()))
                    .child(div().text_size(px(sizes(cx).text - 1.)).text_color(colors.muted).child(row.space.clone()))
                    .children(
                        hint.map(|hint| div().text_size(px(sizes(cx).text - 1.)).text_color(colors.danger).child(hint)),
                    )
                    // The empty bar keeps its place, so the page does not move when the drive answers.
                    .child(div().mt(px(9.)).h(px(5.)).rounded(px(3.)).bg(colors.line).overflow_hidden().children(
                        row.used.map(|used| div().h_full().w(relative(used)).rounded(px(3.)).bg(colors.accent)),
                    )),
            )
            .on_click(cx.listener(move |view, event, window, cx| {
                view.click(&root, ItemKind::Folder, event, window, cx);
            }));
    // Beside the card and not inside it, so that each can be reached and named by itself.
    let eject = eject
        .map(|eject| div().occlude().absolute().top_0().bottom_0().right(px(12.)).flex().items_center().child(eject));
    div().relative().child(card).children(eject)
}
