//! Files that the locked program shows, and texts that are shown with their form.

use std::{path::Path, sync::Arc};

use backend_core::preview::{Table, read_json, read_text};
use backend_system::media::{MediaError, PreviewFile, SharedMemory};
use plugin_api::viewer::{Answer, Kind, View, What};

use super::{
    Parts, Picture, Preview, is_picture,
    viewer::{Facts, OpenFile, Playable, picture},
};
use crate::Cancel;

const ENDINGS: [(Kind, &[&str]); 5] = [
    (Kind::Pdf, &["pdf"]),
    (Kind::Font, &["ttf", "otf", "ttc", "otc", "woff", "woff2"]),
    (Kind::Icon, &["ico", "cur"]),
    (Kind::Model, &["stl", "obj", "ply", "glb", "gltf", "3mf"]),
    (
        Kind::Media,
        &[
            "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "asf", "mpg", "mpeg", "m2ts", "mts", "ts", "3gp", "3g2",
            "mp3", "wav", "m4a", "aac", "flac", "wma", "ogg", "oga", "opus", "aif", "aiff", "amr", "ac3", "mka",
        ],
    ),
];
/// Larger ones are shown as plain text, which opens at any size.
const MOST_WRITTEN: u64 = 1 << 20;
const MOST_JSON: u64 = 16 << 20;
/// Only the beginning of a larger table is read.
const MOST_TABLE: u64 = 16 << 20;
/// From where a model is seen first.
pub const FIRST_VIEW: View = View { around: 0.6, above: 0.45, zoom: 1. };

/// The pages of a PDF file or a font.
#[derive(Clone)]
pub struct Pages {
    pub(super) file: OpenFile,
    /// The size of each page. Only their shape matters.
    pub sizes: Arc<[(f32, f32)]>,
}

#[derive(Clone)]
pub struct Model {
    pub(super) file: OpenFile,
    pub triangles: u64,
}

/// A sound or a video.
#[derive(Clone)]
pub struct OpenMedia {
    pub(super) file: OpenFile,
    pub facts: Playable,
}

pub fn kind_of(ending: &str) -> Option<Kind> {
    ENDINGS.iter().find(|(_, endings)| endings.contains(&ending)).map(|(kind, _)| *kind)
}

/// Whether the name says that the file has pages, sizes, a model or a video, which all need more room than text.
pub fn is_viewed(path: &Path) -> bool {
    path.extension().is_some_and(|ending| kind_of(&ending.to_string_lossy().to_ascii_lowercase()).is_some())
}

/// Opens the file in the locked program. `None` when it is a file for somebody else.
pub fn viewed(
    parts: &Parts,
    path: &Path,
    password: Option<String>,
    cancel: &Cancel,
) -> Option<Result<Preview, &'static str>> {
    let was_asked = password.is_some();
    Some(match parts.viewer.open(path, password, cancel)? {
        Ok((file, Facts::Pages(sizes))) => Ok(Preview::Pages(Pages { file, sizes: sizes.into() })),
        Ok((file, Facts::Sizes(sizes))) => icon(&file, &sizes, cancel).map(Preview::Sizes),
        Ok((file, Facts::Model { triangles })) => Ok(Preview::Model(Model { file, triangles })),
        Ok((file, Facts::Media(facts))) => Ok(Preview::Media(OpenMedia { file, facts })),
        Err("needs_password" | "wrong_password") => Ok(Preview::Password { is_wrong: was_asked }),
        // It has the ending of a model, but is something else.
        Err("no_preview") => return None,
        Err(code) => Err(code),
    })
}

fn icon(file: &OpenFile, sizes: &[(u32, u32)], cancel: &Cancel) -> Result<Vec<Picture>, &'static str> {
    let pictures = sizes.iter().zip(0..).map(|((width, height), at)| {
        let picture = file.page(at, *width, *height as f32 / *width as f32, cancel)?;
        if (picture.width, picture.height) == (*width, *height) { Ok(picture) } else { Err("damaged") }
    });
    // One broken size does not hide the others.
    let good: Vec<_> = pictures.filter_map(Result::ok).collect();
    if good.is_empty() { Err("damaged") } else { Ok(good) }
}

/// One picture of the file that fits `edge` pixels, for a card or the panel beside the files. `None` when it is a
/// file for somebody else.
pub fn first_look(parts: &Parts, path: &Path, edge: u32, cancel: &Cancel) -> Option<Result<Picture, &'static str>> {
    if is_picture(path) {
        // Windows' own small pictures show icons too, and are saved.
        return None;
    }
    let shown = viewed(parts, path, None, cancel)?;
    Some(shown.and_then(|shown| match shown {
        Preview::Pages(pages) => {
            let (width, height) = pages.sizes[0];
            pages.file.page(0, (edge as f32 * (width / height).min(1.)) as u32, height / width, cancel)
        }
        Preview::Sizes(pictures) => pictures.into_iter().next().ok_or("damaged"),
        Preview::Model(model) => model.file.model(FIRST_VIEW, (edge, edge * 2 / 3), cancel),
        Preview::Media(media) => still(&media, edge, cancel),
        _ => Err("no_preview"),
    }))
}

/// A picture from near the beginning of a video. The very beginning is often black.
fn still(media: &OpenMedia, edge: u32, cancel: &Cancel) -> Result<Picture, &'static str> {
    const PARTS: usize = 20;
    let (width, height) = media.facts.picture.ok_or("no_preview")?;
    let scale = (edge as f32 / width.max(height) as f32).min(1.);
    let [width, height] = [width, height].map(|side| (side as f32 * scale).ceil() as u32 + 2);
    let canvas = SharedMemory::new(width as usize * height as usize * 4 + (1 << 20)).map_err(|_| "windows_error")?;
    let mut seek = Some(media.facts.seconds / 10.);
    for _ in 0..PARTS {
        let what = |canvas| What::Play { seek, width, height, canvas };
        let Answer::Played(played) = media.file.ask(what, Some(&canvas), &mut |_| (), cancel)? else { break };
        if let Some((_, width, height)) = played.picture {
            return picture(&canvas, width, height);
        }
        seek = None;
    }
    Err("no_preview")
}

/// Markdown, tables and JSON with their form. `None` when it is another file, or one that only opens as plain text.
pub fn formatted(path: &Path) -> Result<Option<Preview>, MediaError> {
    let Some(ending) = path.extension().map(|ending| ending.to_string_lossy().to_ascii_lowercase()) else {
        return Ok(None);
    };
    let text = |most, may_be_cut| -> Result<Option<(String, bool)>, MediaError> {
        let file = PreviewFile::open(path)?;
        let is_whole = file.size() <= most;
        if !is_whole && !may_be_cut {
            return Ok(None);
        }
        let mut bytes = vec![0; file.size().min(most) as usize];
        let got = file.read_at(0, &mut bytes)?;
        bytes.truncate(got);
        if !is_whole {
            // Not in the middle of a row. Letters with two bytes end with a zero.
            let end = memchr::memrchr(b'\n', &bytes).map_or(0, |end| (end + 1).next_multiple_of(2));
            bytes.truncate(end.min(bytes.len()));
        }
        Ok(read_text(&bytes, is_whole).map(|text| (text, is_whole)))
    };
    Ok(match ending.as_str() {
        "md" | "markdown" | "mdown" | "mkd" => text(MOST_WRITTEN, false)?
            .filter(|(text, _)| !text.trim().is_empty())
            .map(|(text, _)| Preview::Written(text)),
        "csv" | "tsv" | "tab" => text(MOST_TABLE, true)?.and_then(|(text, is_whole)| {
            let mut table = Table::read(&text);
            table.is_cut |= !is_whole;
            (!table.rows.is_empty()).then_some(Preview::Table(table))
        }),
        "json" | "geojson" | "webmanifest" | "har" | "ipynb" => {
            text(MOST_JSON, false)?.and_then(|(text, _)| read_json(&text)).map(Preview::Tree)
        }
        _ => None,
    })
}

#[cfg(test)]
#[path = "../../tests/unit/media/open.rs"]
mod tests;
