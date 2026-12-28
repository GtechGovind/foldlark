//! What a photo, a song or a document says about itself, as one clear sheet.

use std::{path::PathBuf, time::SystemTime};

use backend_engine::media::Sheet;
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, Pixels, Render, Role, ScrollHandle, SharedString, Task, Window, div,
    point, prelude::*, px,
};
use gpui_component::scroll::ScrollableElement;

use super::folder::exact;
use crate::{
    app::Backend,
    ui::{
        text::{size, t},
        theme::{colors, letters},
    },
};

/// Our texts and Windows' names, part by part.
const PARTS: [(&str, &[(&str, &str)]); 5] = [
    (
        "preview.sheet.picture",
        &[
            ("properties.detail.dimensions", "System.Image.Dimensions"),
            ("preview.sheet.depth", "System.Image.BitDepth"),
            ("properties.detail.taken", "System.Photo.DateTaken"),
        ],
    ),
    (
        "preview.sheet.camera",
        &[
            ("preview.sheet.maker", "System.Photo.CameraManufacturer"),
            ("preview.sheet.model", "System.Photo.CameraModel"),
            ("preview.sheet.exposure", "System.Photo.ExposureTime"),
            ("preview.sheet.aperture", "System.Photo.FNumber"),
            ("preview.sheet.iso", "System.Photo.ISOSpeed"),
            ("preview.sheet.focal", "System.Photo.FocalLength"),
            ("preview.sheet.flash", "System.Photo.Flash"),
        ],
    ),
    (
        "preview.sheet.about",
        &[
            ("properties.detail.title", "System.Title"),
            ("properties.detail.subject", "System.Subject"),
            ("properties.detail.author", "System.Author"),
            ("properties.detail.tags", "System.Keywords"),
            ("properties.detail.comment", "System.Comment"),
            ("properties.detail.copyright", "System.Copyright"),
            ("properties.detail.pages", "System.Document.PageCount"),
            ("properties.detail.words", "System.Document.WordCount"),
            ("preview.sheet.program", "System.ApplicationName"),
        ],
    ),
    (
        "preview.sheet.music",
        &[
            ("properties.detail.artist", "System.Music.Artist"),
            ("properties.detail.album", "System.Music.AlbumTitle"),
            ("properties.detail.album_artist", "System.Music.AlbumArtist"),
            ("properties.detail.track", "System.Music.TrackNumber"),
            ("properties.detail.year", "System.Media.Year"),
            ("properties.detail.genre", "System.Music.Genre"),
        ],
    ),
    (
        "preview.sheet.media",
        &[
            ("properties.detail.length", "System.Media.Duration"),
            ("properties.detail.bitrate", "System.Audio.EncodingBitrate"),
            ("preview.sheet.channels", "System.Audio.ChannelCount"),
            ("properties.detail.width", "System.Video.FrameWidth"),
            ("properties.detail.height", "System.Video.FrameHeight"),
            ("preview.sheet.rate", "System.Video.FrameRate"),
        ],
    ),
];
const LABEL: f32 = 150.;
const STEP: Pixels = px(60.);

pub struct SheetView {
    parts: Vec<Part>,
    problem: Option<&'static str>,
    scroll: ScrollHandle,
    _reading: Task<()>,
}

struct Part {
    title: &'static str,
    lines: Vec<(&'static str, SharedString)>,
}

impl SheetView {
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let engine = Backend::engine(cx);
        let names = PARTS.iter().flat_map(|(_, lines)| lines.iter().map(|(_, name)| *name)).collect();
        let reading = engine.media.sheet(path.clone(), names);
        let reading = cx.spawn(async move |this, cx| {
            let sheet = match reading {
                Ok(reading) => reading.next().await.unwrap_or(Err("read_failed")),
                Err(_) => Err("no_thread"),
            };
            // An error means that the preview has closed.
            let _ = this.update(cx, |this: &mut Self, cx| {
                match sheet {
                    Ok(sheet) => this.parts = parts(&path, &sheet, engine.files.clock_offset()),
                    Err(code) => this.problem = Some(code),
                }
                cx.notify();
            });
        });
        Self { parts: Vec::new(), problem: None, scroll: ScrollHandle::new(), _reading: reading }
    }

    pub fn problem(&self) -> Option<&'static str> {
        self.problem
    }

    pub fn is_here(&self) -> bool {
        !self.parts.is_empty()
    }

    /// Returns whether the key did something here.
    pub fn key(&self, key: &str, cx: &mut Context<Self>) -> bool {
        cx.notify();
        scroll_by_key(&self.scroll, key)
    }
}

/// Moves something that scrolls. Returns whether the key does that.
pub fn scroll_by_key(scroll: &ScrollHandle, key: &str) -> bool {
    let page = scroll.bounds().size.height * 0.9;
    let (now, most) = (scroll.offset(), scroll.max_offset().y);
    let to = match key {
        "up" => now.y + STEP,
        "down" => now.y - STEP,
        "pageup" => now.y + page,
        "pagedown" => now.y - page,
        "home" => px(0.),
        "end" => -most,
        _ => return false,
    };
    scroll.set_offset(point(now.x, to.clamp(-most, px(0.))));
    true
}

fn parts(path: &std::path::Path, sheet: &Sheet, offset: i64) -> Vec<Part> {
    let date = |date: Option<SystemTime>| date.map(|date| exact(date, offset)).unwrap_or_default();
    let folder = path.parent().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default();
    let file = [
        ("preview.sheet.size", size(sheet.size)),
        ("preview.sheet.created", date(sheet.created)),
        ("preview.sheet.changed", date(sheet.modified)),
        ("preview.sheet.folder", folder),
    ];
    let mut details = sheet.details.iter();
    let inside = PARTS.iter().map(|(title, lines)| {
        let lines = lines.iter().zip(details.by_ref()).map(|((label, _), shown)| (*label, shown.clone())).collect();
        (*title, lines)
    });
    // First what is special about this file.
    let inside: Vec<(&'static str, Vec<_>)> = inside.collect();
    let all = inside.into_iter().chain([("preview.sheet.file", file.to_vec())]);
    all.map(|(title, lines)| {
        let lines = lines.into_iter().filter(|(_, shown)| !shown.is_empty());
        Part { title, lines: lines.map(|(label, shown)| (label, shown.into())).collect() }
    })
    .filter(|part| !part.lines.is_empty())
    .collect()
}

impl Render for SheetView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let parts: Vec<_> = self.parts.iter().map(|part| lines(part.title, &part.lines, cx)).collect();
        sheet("preview-sheet", t("preview.sheet"), parts, &self.scroll)
    }
}

/// A page with parts below each other that scrolls.
pub fn sheet(id: &'static str, label: &'static str, parts: Vec<AnyElement>, scroll: &ScrollHandle) -> impl IntoElement {
    let page = div()
        .id(id)
        .debug_selector(move || id.into())
        .role(Role::Document)
        .aria_label(label)
        .size_full()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .child(div().flex().flex_col().gap(px(24.)).px(px(30.)).pb(px(10.)).children(parts));
    div().relative().size_full().child(page).vertical_scrollbar(scroll)
}

/// A title with names and values below it.
pub fn lines(title: &'static str, lines: &[(&'static str, SharedString)], cx: &gpui::App) -> AnyElement {
    let muted = colors(cx).muted;
    let rows = lines.iter().map(|(label, value)| {
        div()
            .id(*label)
            .role(Role::Paragraph)
            .aria_label(format!("{}: {value}", t(label)))
            .flex()
            .gap(px(12.))
            .child(div().w(px(LABEL)).flex_none().text_color(muted).child(t(label)))
            .child(div().flex_1().min_w_0().font_weight(FontWeight(520.)).child(value.clone()))
    });
    part(title, cx).children(rows).into_any_element()
}

/// The title of a part, ready for its rows.
pub fn part(title: &'static str, cx: &gpui::App) -> gpui::Div {
    div().flex().flex_col().gap(px(9.)).child(
        div()
            .id(title)
            .role(Role::Heading)
            .aria_label(t(title))
            .text_size(letters(13., cx))
            .font_weight(FontWeight(640.))
            .text_color(colors(cx).muted)
            .child(t(title)),
    )
}

#[cfg(test)]
#[path = "../../tests/unit/preview/sheet.rs"]
mod tests;
