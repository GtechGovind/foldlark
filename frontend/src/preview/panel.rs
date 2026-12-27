//! The frame around the preview: name, buttons and what to say when there is nothing to show.

use backend_core::preview::Encoding;
use gpui::{
    AnyElement, App, Bounds, Context, Entity, FontWeight, IntoElement, MouseButton, Pixels, Render, Rgba, Role,
    SharedString, Window, div, point, prelude::*, px, size, text,
};
use gpui_component::{
    FocusTrapElement, Icon,
    button::{Button, ButtonVariants},
};

use super::{Content, Preview, PreviewEvent, Shown, picture::PictureView};
use crate::ui::{
    icons::icon,
    text::{t, t_with},
    theme::{self, colors},
};

const HEADER: Pixels = px(56.);
const FOOTER: Pixels = px(36.);

/// A small window, also a normal one at 200% scale, has no space to give away.
fn is_small(window: &Window) -> bool {
    window.viewport_size().width < px(700.)
}

/// Space around the panel.
fn margin(window: &Window) -> Pixels {
    if is_small(window) { px(12.) } else { px(32.) }
}

/// Where the file itself is drawn. The frame has fixed sizes, so this is known before drawing.
pub fn body(window: &Window) -> Bounds<Pixels> {
    let (outside, margin) = (window.viewport_size(), margin(window));
    // The frame has a line of one pixel on each side.
    let width = (outside.width - margin * 2. - px(2.)).max(px(1.));
    let height = (outside.height - margin * 2. - HEADER - FOOTER - px(2.)).max(px(1.));
    Bounds::new(point(margin + px(1.), margin + HEADER + px(1.)), size(width, height))
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(shown) = &self.shown else { return div().into_any_element() };
        let colors = colors(cx);
        let body = body(window).size;
        let content = match &shown.content {
            Content::Opening { slow: false } => div().into_any_element(),
            Content::Opening { slow: true } => {
                div().text_color(colors.muted).child(text!(t("preview.opening"))).into_any_element()
            }
            Content::Picture(view) => view.clone().into_any_element(),
            Content::Text(view) => view.clone().into_any_element(),
            Content::Problem(code) => problem(code, colors.muted),
        };
        div()
            .focus_trap("preview", &self.focus)
            .role(Role::Dialog)
            .aria_label(t_with("preview.title", &shown.name))
            .on_key_down(cx.listener(Self::key))
            .absolute()
            .inset_0()
            .occlude()
            .bg(Rgba { a: 0.75, ..colors.background })
            .p(margin(window))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.hide(cx)))
            .child(
                div()
                    .id("preview-panel")
                    .size_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .bg(colors.panel)
                    .border_1()
                    .border_color(colors.line)
                    .rounded(px(12.))
                    // A click in the panel does not close it.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(header(shown, is_small(window), cx))
                    .child(
                        div()
                            .h(body.height)
                            .w_full()
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .overflow_hidden()
                            .bg(colors.background)
                            .child(content),
                    )
                    .child(footer(shown, colors.muted, cx)),
            )
            .into_any_element()
    }
}

fn header(shown: &Shown, small: bool, cx: &mut Context<Preview>) -> impl IntoElement {
    let colors = colors(cx);
    let picture = if let Content::Picture(view) = &shown.content { Some(view.clone()) } else { None };
    // Opening an online file would download it, and a file that is gone cannot be opened.
    let can_open = !matches!(shown.content, Content::Problem("cloud_only" | "not_found"));
    div()
        .h(HEADER)
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(14.))
        .child(
            button("preview-previous", "back", "preview.previous")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::Previous))),
        )
        .child(
            button("preview-next", "forward", "preview.next")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::Next))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px(px(6.))
                .truncate()
                .text_size(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text!(shown.name.clone())),
        )
        .children(picture.map(|view| picture_buttons(&view, cx)))
        .when(can_open, |header| {
            header.child(
                Button::new("preview-open")
                    .outline()
                    .label(t("preview.open"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_file(window, cx))),
            )
        })
        .when(!small, |header| {
            header.child(
                div()
                    .px(px(6.))
                    .border_1()
                    .border_color(colors.line)
                    .rounded(px(5.))
                    .font_family(theme::MONO)
                    .text_size(px(12.))
                    .text_color(colors.muted)
                    .child(t("preview.space")),
            )
        })
        .child(button("preview-close", "close", "preview.close").on_click(cx.listener(|this, _, _, cx| this.hide(cx))))
}

fn picture_buttons(view: &Entity<PictureView>, cx: &App) -> impl IntoElement + use<> {
    let on = |button: Button, act: fn(&mut PictureView, &mut Window, &mut Context<PictureView>)| {
        let view = view.clone();
        button.on_click(move |_, window, cx| view.update(cx, |view, cx| act(view, window, cx)))
    };
    let percent = SharedString::from(format!("{}%", view.read(cx).percent()));
    let fit = Button::new("preview-fit").ghost().label(percent).tooltip(t("preview.fit"));
    div()
        .flex()
        .items_center()
        .gap(px(2.))
        .child(on(button("preview-zoom-out", "minimize", "preview.zoom_out"), PictureView::zoom_out))
        .child(on(fit.accessibility_label(t("preview.fit")), PictureView::fit))
        .child(on(button("preview-zoom-in", "plus", "preview.zoom_in"), PictureView::zoom_in))
        .child(on(Button::new("preview-rotate").outline().label(t("preview.rotate")), PictureView::rotate))
}

fn button(id: &'static str, icon: &'static str, name: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .icon(Icon::empty().path(format!("icons/{icon}.svg")))
        .tooltip(t(name))
        .accessibility_label(t(name))
        .debug_selector(|| id.into())
}

fn footer(shown: &Shown, color: Rgba, cx: &App) -> impl IntoElement + use<> {
    let (left, right) = match &shown.content {
        Content::Picture(_) => (t("preview.hint_picture"), None),
        Content::Text(view) => {
            let view = view.read(cx);
            let encoding = match view.encoding() {
                Encoding::Utf8 => "preview.utf8",
                Encoding::Utf16Le | Encoding::Utf16Be => "preview.utf16",
                Encoding::Windows1252 => "preview.windows_1252",
            };
            let hint = if view.has_numbers() { "preview.hint_text" } else { "preview.no_numbers" };
            (t(hint), Some(t(encoding)))
        }
        _ => (t("preview.hint_text"), None),
    };
    div()
        .h(FOOTER)
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(20.))
        .text_size(px(12.5))
        .text_color(color)
        .child(div().min_w_0().truncate().child(text!(left)))
        .children(right.map(|right| text!(right)))
}

fn problem(code: &'static str, color: Rgba) -> AnyElement {
    div()
        .id("preview-problem")
        .role(Role::Alert)
        .aria_label(problem_text(code))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.))
        .max_w_full()
        .px(px(20.))
        .text_center()
        .text_size(px(14.))
        .text_color(color)
        .child(icon("eye", px(32.)).text_color(color))
        .child(problem_text(code))
        .into_any_element()
}

pub(super) fn problem_text(code: &str) -> &'static str {
    t(match code {
        "not_found" => "preview.not_found",
        "access_denied" => "preview.access_denied",
        "in_use" => "preview.in_use",
        "cloud_only" => "preview.cloud_only",
        "no_codec" => "preview.no_codec",
        "no_preview" => "preview.no_preview",
        "damaged" => "preview.damaged",
        "too_large" => "preview.too_large",
        "folder" => "preview.folder",
        _ => "preview.failed",
    })
}
