//! What lies on the preview: ways to other files and zooming, how far a file is here, and placeholders.

use gpui::{
    AnyElement, App, Bounds, Context, ElementId, Entity, FontWeight, IntoElement, MouseButton, Pixels, Role,
    SharedString, Size, Stateful, Window, div, prelude::*, px, relative,
};
use gpui_component::tooltip::Tooltip;

use super::{
    Content, Preview, PreviewEvent, Shown,
    panel::{CORNERS, Kind, body},
};
use crate::ui::{
    controls::pressable,
    icons::icon,
    motion,
    text::{size, t},
    theme::{colors, low_shadow, small_shadow},
    touch,
};

/// The buttons on the preview show while the pointer is anywhere over it.
pub const GROUP: &str = "preview";
const SIDE: f32 = 44.;
const ZOOM: f32 = 38.;
/// The least room beside the panel in which the buttons lie next to it.
const BESIDE: f32 = 72.;
/// How long the lines of a text that is still read look.
const LINES: [f32; 9] = [0.12, 0.46, 0.38, 0.3, 0.52, 0.34, 0.42, 0.26, 0.18];

/// A button that shows under the pointer, and when the keyboard is on it.
fn tool(id: &'static str, label: &'static str, always: bool, cx: &App) -> Stateful<gpui::Div> {
    let colors = colors(cx);
    div()
        .id(id)
        .debug_selector(|| id.into())
        .role(Role::Button)
        .aria_label(t(label))
        .tooltip(move |window, cx| Tooltip::new(t(label)).build(window, cx))
        .tab_index(0)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(colors.panel)
        .shadow(low_shadow(cx))
        .border_1()
        .border_color(gpui::transparent_black())
        .when(!always && !touch::is_on(), |tool| tool.opacity(0.).group_hover(GROUP, |tool| tool.opacity(1.)))
        .focus_visible(move |tool| tool.opacity(1.).border_color(colors.accent_text))
        // The panel closes on a click beside it.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// To the file before and the one after.
pub fn beside(frame: Bounds<Pixels>, cx: &Context<Preview>) -> [impl IntoElement + use<>; 2] {
    let free = f32::from(frame.origin.x);
    let from_edge = if free >= BESIDE { free - SIDE - 14. } else { free + 28. };
    let top = frame.center().y - px(SIDE / 2.);
    let side = |id, name, label, event: PreviewEvent| {
        tool(id, label, false, cx)
            .absolute()
            .top(top)
            .size(px(SIDE))
            .rounded_full()
            .child(icon(name, px(20.)).text_color(colors(cx).text))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(event.clone())))
    };
    [
        side("preview-previous", "back", "preview.previous", PreviewEvent::Previous).left(px(from_edge)),
        side("preview-next", "forward", "preview.next", PreviewEvent::Next).right(px(from_edge)),
    ]
}

/// What can be made larger and smaller.
pub trait Zoom: Render {
    /// The size compared to the usual one.
    fn percent(&self) -> u32;
    fn zoom_in(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn zoom_out(&mut self, window: &mut Window, cx: &mut Context<Self>);
    /// Back to the usual size.
    fn fit(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

/// The size of a picture, a page or a model, in the lower right corner of it.
pub fn zoom(shown: &Shown, frame: Bounds<Pixels>, window: &Window, cx: &App) -> Option<AnyElement> {
    if shown.closer.other.is_some() {
        return None;
    }
    let kind = shown.kind();
    match &shown.content {
        Content::Picture(view) => Some(zoom_buttons(view, kind, "preview.fit", frame, window, cx)),
        Content::Pages(view) => Some(zoom_buttons(view, kind, "preview.fit_page", frame, window, cx)),
        Content::Model(view) => Some(zoom_buttons(view, kind, "preview.fit_model", frame, window, cx)),
        _ => None,
    }
}

fn zoom_buttons<V: Zoom>(
    view: &Entity<V>,
    kind: Kind,
    fit: &'static str,
    frame: Bounds<Pixels>,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let percent = view.read(cx).percent();
    let is_zoomed = percent != 100;
    let on = |id, label, act: fn(&mut V, &mut Window, &mut Context<V>)| {
        let view = view.clone();
        tool(id, label, is_zoomed, cx)
            .h(px(ZOOM))
            .min_w(px(ZOOM))
            .rounded(px(10.))
            .on_click(move |_, window, cx| view.update(cx, |view, cx| act(view, window, cx)))
    };
    let (body, room) = (body(kind, window), window.viewport_size());
    let color = colors(cx).text;
    div()
        .absolute()
        // Beside the scroll bar of the pages.
        .right(room.width - frame.right() + px(super::panel::PAD + 16.))
        .bottom(room.height - body.bottom() + px(12.))
        .flex()
        .gap(px(6.))
        .child(
            on("preview-zoom-out", "preview.zoom_out", V::zoom_out).child(icon("minimize", px(20.)).text_color(color)),
        )
        .child(
            on("preview-fit", fit, V::fit)
                .px(px(10.))
                .font_weight(FontWeight(600.))
                .child(SharedString::from(format!("{percent}%"))),
        )
        .child(on("preview-zoom-in", "preview.zoom_in", V::zoom_in).child(icon("plus", px(20.)).text_color(color)))
        .into_any_element()
}

/// How much of a large file on another computer is here, and the way to stop it.
pub fn progress(shown: &Shown, cx: &Context<Preview>) -> Option<impl IntoElement + use<>> {
    let (done, total) = shown.progress.filter(|_| shown.is_loading)?;
    let colors = colors(cx);
    let words = of(done, total);
    let cancel = pressable("preview-cancel", t("preview.cancel"), cx)
        .debug_selector(|| "preview-cancel".into())
        .px(px(4.))
        .rounded(px(8.))
        .cursor_pointer()
        .text_color(colors.accent_text)
        .font_weight(FontWeight(640.))
        .child(t("preview.cancel"))
        .on_click(cx.listener(|this, _, _, cx| this.stop(cx)));
    let pill = div()
        .id("preview-progress")
        .role(Role::Status)
        .aria_label(words.clone())
        .w(px(230.))
        .h(px(45.))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_between()
        .rounded(px(14.))
        .bg(colors.panel)
        .shadow(small_shadow(cx))
        .child(motion::spinner(18., cx))
        .child(div().font_weight(FontWeight(600.)).child(words))
        .child(cancel);
    Some(div().absolute().bottom(px(22.)).left_0().right_0().flex().justify_center().child(pill))
}

/// Such as "32 of 84 MB". The unit is said twice only when it differs.
pub(super) fn of(done: u64, total: u64) -> String {
    let (mut done, total) = (size(done), size(total));
    if let (Some((number, unit)), Some((_, same))) = (done.clone().split_once(' '), total.split_once(' '))
        && unit == same
    {
        done = number.into();
    }
    t("preview.done_of").replacen("{}", &done, 1).replacen("{}", &total, 1)
}

/// Stands for a file that takes a while.
pub fn placeholder(kind: Kind, room: Size<Pixels>, cx: &App) -> AnyElement {
    let line = colors(cx).line;
    let whole = div().id("preview-waiting").debug_selector(|| "preview-waiting".into()).size_full();
    let whole = whole.role(Role::Status).aria_label(t("preview.opening"));
    let id = ElementId::from("preview-breath");
    if kind != Kind::Text {
        return whole.child(motion::waiting(div().size_full().rounded(px(CORNERS)).bg(line), id)).into_any_element();
    }
    let bars = LINES.map(|part| div().h(px(10.)).w(relative(part)).flex_none().rounded(px(5.)).bg(line));
    let lines = div().w(room.width).pt(px(8.)).pl(px(66.)).flex().flex_col().gap(px(15.)).children(bars);
    whole.child(motion::waiting(lines, id)).into_any_element()
}
