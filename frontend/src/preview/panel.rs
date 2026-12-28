//! The frame around the preview: name, buttons and what to say when there is nothing to show.

use std::path::Path;

use backend_core::preview::Encoding;
use gpui::{
    AnyElement, App, Bounds, Context, FontWeight, IntoElement, MouseButton, Pixels, Render, Role, Window, div, point,
    prelude::*, px, size,
};
use gpui_component::{ActiveTheme, FocusTrapElement};

use super::{Content, Preview, Shown, strip, tools};
use crate::transfers::{error, is_about_archives};
use crate::ui::{
    controls::{icon_button, quiet, text_button},
    icons::icon,
    motion,
    text::{number, size as bytes, t, t_with},
    theme::{colors, shadow, sizes},
};

const HEADER: f32 = 70.;
/// Around the file, inside the panel.
pub const PAD: f32 = 20.;
/// Above and below text.
const TEXT_PAD: f32 = 18.;
/// The panel is never closer than this to the edge of the window.
const EDGE: f32 = 12.;
pub const CORNERS: f32 = 12.;

/// A picture gets more room than text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Text,
}

/// The panel in the window. It has fixed sizes, so everything in it is known before drawing.
pub fn frame(kind: Kind, window: &Window) -> Bounds<Pixels> {
    let room = window.viewport_size();
    let (room_x, room_y) = (f32::from(room.width), f32::from(room.height));
    // The usual size, and how much a large window keeps free around it.
    let (usual, free, above) = match kind {
        Kind::Picture => ((1040., 726.), (400., 174.), 78. / 174.),
        Kind::Text => ((900., 610.), (540., 290.), 110. / 290.),
    };
    let fit = |room: f32, usual: f32, free: f32| (room - free).max(usual.min(room - 2. * EDGE)).max(1.);
    let (width, height) = (fit(room_x, usual.0, free.0), fit(room_y, usual.1, free.1));
    let top = ((room_y - height) * above).max(EDGE);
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
        Kind::Picture => (PAD, 0.),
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
            Content::Opening if shown.is_slow => tools::placeholder(kind, body, cx),
            Content::Opening => div().into_any_element(),
            Content::Picture(view) => view.clone().into_any_element(),
            Content::Text(view) => view.clone().into_any_element(),
            Content::Archive(view) => view.clone().into_any_element(),
            Content::Problem(code) => problem(code, cx),
        };
        let paper = match (kind, colors.dark) {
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
            .child(header(shown, cx))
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

fn header(shown: &Shown, cx: &mut Context<Preview>) -> impl IntoElement + use<> {
    let muted = colors(cx).muted;
    // Only what works on a file that is here. Quick files never get here, so their buttons do not flash.
    let waits = shown.is_loading && shown.is_slow;
    // Opening an online file would download it, and a file that is gone cannot be opened.
    let can_open = !waits && !matches!(shown.content, Content::Problem("cloud_only" | "not_found"));
    let mut buttons = Vec::new();
    match &shown.content {
        Content::Picture(view) if !waits => {
            let view = view.clone();
            let turn = icon_button("preview-rotate", "rotate", t("preview.rotate"))
                .on_click(move |_, window, cx| view.update(cx, |view, cx| view.rotate(window, cx)));
            buttons.push(turn);
            if !is_in_bin(&shown.path) {
                let delete = icon_button("preview-delete", "trash", t("preview.delete"));
                buttons.push(delete.on_click(cx.listener(|this, _, window, cx| this.delete(window, cx))));
            }
        }
        Content::Text(view) if view.read(cx).is_whole() => {
            let view = view.clone();
            let copy = icon_button("preview-copy", "copy", t("preview.copy_all"));
            buttons.push(copy.on_click(move |_, _, cx| {
                let text = view.read(cx).all();
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            }));
        }
        _ => {}
    }
    div()
        .h(px(HEADER))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(10.))
        .pl(px(24.))
        .pr(px(16.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .id("preview-name")
                        .role(Role::Label)
                        .aria_label(shown.name.clone())
                        .truncate()
                        .text_size(px(17.))
                        .line_height(px(23.))
                        .font_weight(FontWeight(660.))
                        .child(shown.name.clone()),
                )
                // Its place is kept, so that the name does not move when it is known.
                .child(
                    div()
                        .id("preview-facts")
                        .role(Role::Label)
                        .aria_label(facts(shown, cx))
                        .h(px(18.))
                        .line_height(px(18.))
                        .truncate()
                        .text_size(px(13.))
                        .text_color(muted)
                        .child(facts(shown, cx)),
                ),
        )
        .child(div().flex().children(buttons))
        .when(can_open && !is_in_bin(&shown.path), |header| {
            let share = icon_button("preview-share", "share", t("preview.share"));
            header.child(
                share
                    .debug_selector(|| "preview-share".into())
                    .on_click(cx.listener(|this, _, window, cx| this.share(window, cx))),
            )
        })
        .when(can_open, |header| {
            let open =
                text_button("preview-open", t("preview.open"), true, cx).debug_selector(|| "preview-open".into());
            header.child(open.on_click(cx.listener(|this, _, window, cx| this.open_file(window, cx))))
        })
        .child(
            icon_button("preview-close", "close", t("preview.close"))
                .debug_selector(|| "preview-close".into())
                .on_click(cx.listener(|this, _, _, cx| this.hide(cx))),
        )
}

/// Files in there are deleted from the list, which knows where they came from.
fn is_in_bin(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str().eq_ignore_ascii_case("$Recycle.Bin"))
}

/// Such as "8.4 MB, 4032 x 2688" or "4 KB, 11 lines".
fn facts(shown: &Shown, cx: &App) -> String {
    let mut parts = Vec::new();
    if let Content::Text(view) = &shown.content {
        let view = view.read(cx);
        parts.push(bytes(view.bytes()));
        parts.extend(view.lines().map(|lines| match lines {
            1 => t("preview.one_line").into(),
            lines => t_with("preview.lines", number(lines as usize)),
        }));
        // Nearly every file is UTF-8, so only the others say it.
        match view.encoding() {
            Encoding::Utf8 => {}
            Encoding::Utf16Le | Encoding::Utf16Be => parts.push(t("preview.utf16").into()),
            Encoding::Windows1252 => parts.push(t("preview.windows_1252").into()),
        }
    } else if let Content::Archive(view) = &shown.content {
        return view.read(cx).listing.facts();
    } else if let Some(facts) = shown.facts {
        parts = vec![bytes(facts.size), format!("{} x {}", facts.width, facts.height)];
    }
    if let (true, Some((_, total)), Some(server)) = (shown.is_loading, shown.progress, server(&shown.path)) {
        return t_with("preview.on", bytes(total)).replacen("{}", &server, 1);
    }
    parts.join(", ")
}

/// The computer that has the file, such as "nas.local" of `\\\\nas.local\\photos`.
fn server(path: &Path) -> Option<String> {
    let path = path.to_str()?.strip_prefix(r"\\")?;
    path.split('\\').next().map(str::to_owned).filter(|name| !name.is_empty())
}

fn problem(code: &'static str, cx: &App) -> AnyElement {
    let sign = match code {
        "cloud_only" => "cloud",
        "access_denied" | "in_use" => "lock",
        "folder" => "folder",
        "archive_password" | "archive_wrong_password" | "archive_other_lock" => "lock",
        "no_preview" | "no_codec" => "file",
        _ => "alert",
    };
    div()
        .id("preview-problem")
        .role(Role::Alert)
        .aria_label(problem_text(code))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(16.))
        .max_w_full()
        .px(px(20.))
        .text_center()
        .text_size(px(16.))
        .font_weight(FontWeight(640.))
        .child(icon(sign, px(40.)).text_color(colors(cx).muted))
        .child(problem_text(code))
        .into_any_element()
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
        "damaged" => "preview.damaged",
        "too_large" => "preview.too_large",
        "packed_too_large" => "preview.packed_too_large",
        "folder" => "preview.folder",
        _ => "preview.failed",
    })
}
