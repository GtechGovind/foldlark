//! The frame around the preview, and what to say when there is nothing to show.

use gpui::{
    AnyElement, App, Bounds, Context, Div, FontWeight, IntoElement, MouseButton, Pixels, Render, Role, Window, div,
    point, prelude::*, px, size,
};
use gpui_component::{ActiveTheme, FocusTrapElement};

use super::{Content, Preview, header, strip, tools};
use crate::transfers::{error, is_about_archives};
use crate::ui::{
    controls::quiet,
    icons::icon,
    motion,
    servers::server_problem,
    text::{t, t_with},
    theme::{colors, letters, shadow, sizes},
};
use crate::window::TOP;

pub const HEADER: f32 = 70.;
/// Around the file, inside the panel.
pub const PAD: f32 = 20.;
/// Above and below text.
const TEXT_PAD: f32 = 18.;
/// Free space on both sides of a written page, a table and JSON.
pub const SIDE: f32 = 20.;
/// The panel is never closer than this to the edge of the window.
const EDGE: f32 = 12.;
pub const CORNERS: f32 = 12.;

/// A picture gets more room than text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// With small pictures of the files around below it.
    Picture,
    /// As large as a picture, without the ones below: pages, models and videos.
    Wide,
    Text,
}

/// The panel in the window. It has fixed sizes, so everything in it is known before drawing.
pub fn frame(kind: Kind, window: &Window) -> Bounds<Pixels> {
    let room = window.viewport_size();
    let (room_x, room_y) = (f32::from(room.width), f32::from(room.height));
    // The usual size, and how much a large window keeps free around it.
    let (usual, free, above) = match kind {
        Kind::Picture | Kind::Wide => ((1040., 726.), (400., 174.), 78. / 174.),
        Kind::Text => ((900., 610.), (540., 290.), 110. / 290.),
    };
    let fit = |room: f32, usual: f32, free: f32| (room - free).max(usual.min(room - 2. * EDGE)).max(1.);
    let (width, height) =
        (fit(room_x, usual.0, free.0), fit(room_y, usual.1, free.1).min((room_y - TOP - EDGE).max(1.)));
    // The buttons of the window stay in sight.
    let top = ((room_y - height) * above).max(TOP);
    Bounds::new(point(px((room_x - width) / 2.), px(top)), size(px(width), px(height)))
}

/// Whether the small pictures below a picture have room.
fn has_strip(window: &Window) -> bool {
    window.viewport_size().height >= px(560.)
}

/// Where the file itself is drawn.
pub fn body(kind: Kind, window: &Window) -> Bounds<Pixels> {
    let frame = frame(kind, window);
    let (below, pad) = match kind {
        Kind::Picture if has_strip(window) => (strip::HEIGHT, 0.),
        Kind::Picture | Kind::Wide => (PAD, 0.),
        Kind::Text => (PAD, TEXT_PAD),
    };
    let width = (f32::from(frame.size.width) - 2. * PAD).max(1.);
    let height = (f32::from(frame.size.height) - HEADER - below - 2. * pad).max(1.);
    Bounds::new(frame.origin + point(px(PAD), px(HEADER + pad)), size(px(width), px(height)))
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(shown) = &self.shown else { return div().into_any_element() };
        let colors = colors(cx);
        let kind = shown.kind();
        let (frame, body) = (frame(kind, window), body(kind, window).size);
        let pad = if kind == Kind::Text { TEXT_PAD } else { 0. };
        let inside = match &shown.content {
            _ if shown.closer.other.is_some() => shown.closer.draw().unwrap_or_else(|| div().into_any_element()),
            Content::Opening if shown.is_slow => tools::placeholder(kind, body, cx),
            Content::Problem(code) => problem(code, cx),
            content => content.draw().unwrap_or_else(|| div().into_any_element()),
        };
        let paper = match (kind, colors.dark) {
            // Else it would have a coloured edge at two sides.
            (Kind::Picture, _) => gpui::transparent_black().into(),
            (Kind::Text, true) => colors.background,
            _ => quiet(cx),
        };
        let content = div()
            .relative()
            .mx(px(PAD))
            .h(body.height + px(2. * pad))
            .py(px(pad))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(px(CORNERS))
            .bg(paper)
            .child(inside)
            .children(tools::progress(shown, cx));
        let has_strip = kind == Kind::Picture && has_strip(window);
        // Without other pictures the panel ends below the file, which keeps its place.
        let height = if has_strip && self.strip.is_empty() {
            frame.size.height - px(strip::HEIGHT - PAD)
        } else {
            frame.size.height
        };
        let sheet = div()
            .id("preview-panel")
            .debug_selector(|| "preview-panel".into())
            .absolute()
            .left(frame.origin.x)
            .w(frame.size.width)
            .h(height)
            .flex()
            .flex_col()
            .rounded(px(22.))
            .bg(colors.panel)
            .shadow(shadow(true, cx))
            // A click in the panel does not close it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header::header(shown, self.closer_buttons(cx), cx))
            .child(content)
            .when(has_strip && !self.strip.is_empty(), |sheet| sheet.child(self.strip.draw(&shown.path, cx)));
        let place = div().absolute().inset_0().child(
            // Moves as one piece when it opens. The panel keeps its place in the window.
            motion::appear(
                div()
                    .relative()
                    .size_full()
                    .child(div().absolute().top(frame.origin.y).left_0().right_0().child(sheet)),
                "preview-in",
                cx,
            ),
        );
        div()
            .focus_trap("preview", &self.focus)
            .role(Role::Dialog)
            .aria_label(t_with("preview.title", &shown.name))
            .on_key_down(cx.listener(Self::key))
            .absolute()
            .inset_0()
            .occlude()
            .group(tools::GROUP)
            .bg(cx.theme().overlay)
            .text_color(colors.text)
            .text_size(px(sizes(cx).text))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.hide(cx)))
            .child(place)
            .children(tools::beside(frame, cx))
            .children(tools::zoom(shown, frame, window, cx))
            .into_any_element()
    }
}

fn problem(code: &'static str, cx: &App) -> AnyElement {
    let sign = match code {
        "cloud_only" => "cloud",
        "access_denied" | "in_use" | "unknown_protection" => "lock",
        "folder" => "folder",
        "archive_password" | "archive_wrong_password" | "archive_other_lock" => "lock",
        "no_preview" | "no_codec" | "no_media_codec" | "model_not_supported" => "file",
        _ => "alert",
    };
    let words = problem_text(code);
    sign_and_words(sign, words, cx).id("preview-problem").role(Role::Alert).aria_label(words).into_any_element()
}

/// In place of a file that has nothing to show.
pub(super) fn sign_and_words(sign: &'static str, words: &'static str, cx: &App) -> Div {
    div()
        .size_full()
        .justify_center()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(16.))
        .max_w_full()
        .px(px(20.))
        .text_center()
        .text_size(letters(16., cx))
        .font_weight(FontWeight(640.))
        .child(icon(sign, px(40.)).text_color(colors(cx).muted))
        .child(words)
}

pub(super) fn problem_text(code: &str) -> &'static str {
    if is_about_archives(code) {
        return error(code);
    }
    t(match code {
        "not_found" => "preview.not_found",
        "access_denied" => "preview.access_denied",
        "in_use" => "preview.in_use",
        "cloud_only" => "preview.cloud_only",
        "no_codec" => "preview.no_codec",
        "no_preview" => "preview.no_preview",
        "no_media_codec" => "preview.no_media_codec",
        "damaged" | "not_open" => "preview.damaged",
        "too_large" => "preview.too_large",
        "packed_too_large" => "preview.packed_too_large",
        "too_many_triangles" => "preview.too_many_triangles",
        "too_much_memory" => "preview.too_much_memory",
        "too_slow" => "preview.too_slow",
        "unknown_protection" => "preview.unknown_protection",
        "model_not_supported" => "preview.model_not_supported",
        "needs_other_files" => "preview.needs_other_files",
        "viewer_missing" => "preview.viewer_missing",
        "folder" => "preview.folder",
        _ => return server_problem(code).unwrap_or_else(|| t("preview.failed")),
    })
}
