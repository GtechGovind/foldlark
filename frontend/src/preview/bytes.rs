//! Any file as bytes, at any size. It holds only a part around the visible rows.

use backend_core::preview::{hex_letters, hex_place, hex_row};
use backend_engine::media::Bytes;
use gpui::{
    Context, IntoElement, Pixels, Render, Role, ScrollEvent, SharedString, Task, Window, div, font, prelude::*, px,
};
use gpui_component::scroll::Scrollbar;

use super::{
    panel::{self, Kind},
    scroll_bar::Bar,
    text::letters,
};
use crate::{
    app::Backend,
    ui::{
        text::t,
        theme::{MONO, colors},
    },
};

/// Read at once: many screens.
const PART: usize = 64 << 10;
const GAP: Pixels = px(22.);
const RIGHT: Pixels = px(20.);
/// The scroll bar is as long as for this height at most.
const LONG: Pixels = px(100_000.);

pub struct BytesView {
    path: std::path::PathBuf,
    held: Option<Bytes>,
    /// Bytes in a row.
    wide: usize,
    /// The first visible row, with a part of a row while scrolling.
    top: f64,
    /// Rows that fit.
    fit: f64,
    bar: Bar,
    /// One read at a time. What is visible by then is read next.
    reading: Option<Task<()>>,
    problem: Option<&'static str>,
}

impl BytesView {
    pub fn new(path: std::path::PathBuf, cx: &mut Context<Self>) -> Self {
        let (bar, held) = (Bar::new(gpui::Axis::Vertical), None);
        let mut view = Self { path, held, wide: 16, top: 0., fit: 1., bar, reading: None, problem: None };
        view.read(cx);
        view
    }

    pub fn problem(&self) -> Option<&'static str> {
        self.problem
    }

    /// Whether there is something to see.
    pub fn is_here(&self) -> bool {
        self.held.is_some()
    }

    pub fn size(&self) -> Option<u64> {
        self.held.as_ref().map(|held| held.size)
    }

    /// Returns whether the key did something here.
    pub fn key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let page = (self.fit - 1.).max(1.).floor();
        let top = match key {
            "up" => self.top - 1.,
            "down" => self.top + 1.,
            "pageup" => self.top - page,
            "pagedown" => self.top + page,
            "home" => 0.,
            "end" => f64::MAX,
            _ => return false,
        };
        self.go(top, cx);
        true
    }

    fn rows(&self) -> f64 {
        self.size().unwrap_or(0).div_ceil(self.wide as u64) as f64
    }

    fn most(&self) -> f64 {
        (self.rows() - self.fit).max(0.)
    }

    fn go(&mut self, top: f64, cx: &mut Context<Self>) {
        self.top = top.clamp(0., self.most());
        cx.notify();
    }

    /// The place of the first visible byte, and of the first one after the visible rows.
    fn visible(&self) -> (u64, u64) {
        let start = self.top as u64 * self.wide as u64;
        let end = start + (self.fit as u64 + 2) * self.wide as u64;
        (start, end.min(self.size().unwrap_or(end)).max(start))
    }

    fn has_visible(&self) -> bool {
        let (start, end) = self.visible();
        self.held.as_ref().is_some_and(|held| held.at <= start && end <= held.at + held.bytes.len() as u64)
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        if self.reading.is_some() || self.problem.is_some() {
            return;
        }
        // As much above as below. Always at the start of a row, whatever its width is.
        let at = self.visible().0.saturating_sub(PART as u64 / 2) / 16 * 16;
        let reading = Backend::engine(cx).media.bytes(self.path.clone(), at, PART);
        self.reading = Some(cx.spawn(async move |this, cx| {
            let read = match reading {
                Ok(reading) => reading.next().await.unwrap_or(Err("read_failed")),
                Err(_) => Err("no_thread"),
            };
            // An error means that the preview has closed.
            let _ = this.update(cx, |this, cx| {
                this.reading = None;
                match read {
                    Ok(bytes) => {
                        this.held = Some(bytes);
                        // The file may be shorter by now.
                        this.go(this.top, cx);
                    }
                    Err(code) => this.problem = Some(code),
                }
                cx.notify();
            });
        }));
    }

    #[cfg(test)]
    pub fn shown_row(&self, row: usize) -> Option<String> {
        let start = self.visible().0 + (row * self.wide) as u64;
        self.row_at(start)
    }

    /// `None` while it is not here yet.
    fn row_at(&self, place: u64) -> Option<String> {
        let held = self.held.as_ref()?;
        let from = usize::try_from(place.checked_sub(held.at)?).ok()?;
        let bytes = held.bytes.get(from..)?;
        Some(hex_row(&bytes[..bytes.len().min(self.wide)], self.wide))
    }
}

impl Render for BytesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = panel::body(Kind::Text, window);
        let (letter, row) = letters(cx);
        let text = window.text_system();
        // Without the font a normal width is close enough.
        let one = text.em_advance(text.resolve_font(&font(MONO)), letter).unwrap_or(letter * 0.6).max(px(1.));
        let size = self.size().unwrap_or(0);
        let place = one * hex_place(0, size).len();
        let room = ((body.size.width - place - GAP - RIGHT) / one) as usize;
        let first = self.visible().0;
        self.wide = if hex_letters(16) <= room { 16 } else { 8 };
        self.fit = f64::from(body.size.height / row);
        if let Some(part) = self.bar.take_drag() {
            self.top = self.most() * f64::from(part);
        } else {
            // The same byte stays at the top when a row holds another number of them.
            let rest = self.top.fract();
            self.top = ((first / self.wide as u64) as f64 + rest).clamp(0., self.most());
        }
        if !self.has_visible() {
            self.read(cx);
        }
        let height = row * (self.rows() as f32);
        self.bar.set(body, height.min(LONG), if self.most() > 0. { (self.top / self.most()) as f32 } else { 0. });
        let (start, end) = self.visible();
        let above = row * self.top.fract() as f32;
        let muted = colors(cx).muted;
        let rows = (start..end).step_by(self.wide).enumerate().map(|(index, at)| {
            let words = SharedString::from(self.row_at(at).unwrap_or_default());
            let place_name = hex_place(at, size);
            div()
                .id(("byte-row", index))
                .role(Role::Paragraph)
                .aria_label(format!("{place_name}: {words}"))
                .absolute()
                .top(row * index as f32 - above)
                .h(row)
                .flex()
                .whitespace_nowrap()
                .child(div().w(place).flex_none().mr(GAP).text_color(muted).child(place_name))
                .child(words)
        });
        div()
            .id("preview-bytes")
            .debug_selector(|| "preview-bytes".into())
            .role(Role::Document)
            .aria_label(t("preview.bytes"))
            .relative()
            .size_full()
            .overflow_hidden()
            .font_family(MONO)
            .text_size(letter)
            .line_height(row)
            .text_color(colors(cx).text)
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                this.go(this.top - f64::from(event.delta.pixel_delta(row).y / row), cx);
                cx.stop_propagation();
            }))
            .children(rows)
            .when(self.size() == Some(0), |view| {
                view.flex().items_center().justify_center().text_color(muted).child(t("preview.empty"))
            })
            .child(div().absolute().inset_0().child(Scrollbar::vertical(&self.bar)))
    }
}
