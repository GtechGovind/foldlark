//! The pinned files and folders. They change places by dragging, or from their menu.

use std::{path::Path, rc::Rc};

use backend_core::items::{ItemKind, ItemPath};
use backend_engine::home::{Pin, PinState};
use gpui::{
    AppContext, Context, IntoElement, ParentElement, Render, SharedString, Styled, Window, div, prelude::*, px,
};

use super::{HomeView, draw, menu::Target, words};
use crate::ui::{icons, text::t, theme::colors};

/// A pin on its way to another place, and what is drawn under the pointer.
struct DraggedPin {
    path: ItemPath,
    name: SharedString,
}

impl HomeView {
    /// Makes a pin number `place`, counted from 0.
    pub(super) fn move_pin(&mut self, path: &Path, place: usize, cx: &mut Context<Self>) {
        let saving = self.engine.move_pin(path, place);
        self.watch_saving(saving, cx);
    }

    pub(super) fn draw_pins(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let is_empty = self.is_complete && self.pins.is_empty();
        draw::section("home.pins", None, cx)
            .children(self.pins.iter().enumerate().map(|(place, pin)| draw_pin(pin, place, cx)))
            .when(is_empty, |section| {
                section.child(div().px(px(12.)).text_size(px(13.)).text_color(colors.muted).child(t("home.first.pins")))
            })
    }
}

fn draw_pin(pin: &Rc<Pin>, place: usize, cx: &Context<HomeView>) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let name = words::name(&pin.path);
    let state = match pin.state {
        PinState::Ready => None,
        PinState::Offline => Some(t("home.pin.offline")),
        PinState::Gone => Some(t("home.pin.gone")),
    };
    let label = state.map_or(name.clone(), |state| format!("{name}, {state}").into());
    let (path, kind) = (pin.path.clone(), pin.kind);
    let dragged = pin.path.clone();
    let main = draw::press(("home-pin", place), label, cx)
        .py(px(8.))
        .gap(px(11.))
        .child(match kind {
            ItemKind::Folder => icons::folder(px(22.), cx).into_any_element(),
            ItemKind::File => icons::file(words::color(&pin.path, &colors), px(22.)).into_any_element(),
        })
        .child(div().flex_1().min_w_0().truncate().text_size(px(13.5)).child(name.clone()))
        .children(state.map(|state| div().flex_none().text_size(px(12.5)).text_color(colors.muted).child(state)))
        .when(state.is_some(), |row| row.text_color(colors.muted))
        .on_click(cx.listener(move |view, event, window, cx| view.click(&path, kind, event, window, cx)))
        .on_drag(DraggedPin { path: dragged, name }, |pin, _, _, cx| {
            let copy = DraggedPin { path: pin.path.clone(), name: pin.name.clone() };
            cx.new(|_| copy)
        });
    div()
        .id(("home-pin-place", place))
        .rounded(px(9.))
        .child(draw::row(("home-pin-row", place), main, Target::Pin(pin.clone(), place), cx))
        .drag_over::<DraggedPin>(move |row, _, _, _| row.bg(colors.selected))
        .on_drop(cx.listener(move |view, pin: &DraggedPin, _, cx| view.move_pin(&pin.path, place, cx)))
}

impl Render for DraggedPin {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        div()
            .px(px(12.))
            .py(px(6.))
            .rounded(px(8.))
            .border_1()
            .border_color(colors.accent)
            .bg(colors.raised)
            .text_color(colors.text)
            .text_size(px(13.5))
            .child(self.name.clone())
    }
}
