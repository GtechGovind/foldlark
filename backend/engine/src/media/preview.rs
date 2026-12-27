//! Finds out what a file is and sends the first thing to show.

use std::{
    fs,
    path::Path,
    sync::{Mutex, PoisonError},
    thread,
};

use backend_system::media::{MediaError, PreviewFile, Wanted, load_picture, load_thumbnails};

use super::{OpenText, Parts, Picture, Rows, THUMBNAIL_EDGE, is_picture};
use crate::{Cancel, Events};

/// A smaller picture file opens so fast that a small copy first would only flicker.
const SMALL_COPY_FROM: u64 = 256 << 10;
/// Drawings are read whole.
const MAX_SVG: u64 = 16 << 20;

/// What the window shows for a file.
pub enum Preview {
    /// A small copy to look at while the sharp picture is made.
    Small(Picture),
    Sharp(Picture),
    /// An SVG drawing, drawn by the window in any size. It names no other files.
    Drawing(Vec<u8>),
    Text(OpenText, Rows),
    /// Nothing to show, with a short fixed reason.
    Problem(&'static str),
}

pub fn open(parts: &Parts, path: &Path, edge: u32, columns: usize, events: &Events<Preview>, cancel: &Cancel) {
    let result = match fs::metadata(path) {
        Err(error) => Err(MediaError::from(error).code()),
        Ok(details) if details.is_dir() => Err("folder"),
        Ok(_) if path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("svg")) => {
            drawing(path).map(Preview::Drawing)
        }
        Ok(details) if is_picture(path) => picture(parts, path, &details, edge, events, cancel).map(Preview::Sharp),
        Ok(_) => text(path, columns, cancel),
    };
    if !cancel.is_stopped() {
        events.send(result.unwrap_or_else(Preview::Problem));
    }
}

/// Makes the sharp picture. A big file gets its small copy at the same time, which is ready much sooner.
fn picture(
    parts: &Parts,
    path: &Path,
    details: &fs::Metadata,
    edge: u32,
    events: &Events<Preview>,
    cancel: &Cancel,
) -> Result<Picture, &'static str> {
    let sharp = || load_picture(path, edge, &|| cancel.is_stopped());
    let sharp_done = Mutex::new(false);
    let is_done = || *sharp_done.lock().unwrap_or_else(PoisonError::into_inner);
    let small = || {
        let Ok(saved) = parts.saved() else { return };
        let wanted = [Wanted { path: path.into(), size: details.len(), modified: details.modified().ok() }];
        let stopped = || cancel.is_stopped() || is_done();
        load_thumbnails(&wanted, THUMBNAIL_EDGE, saved, &stopped, &mut |batch| {
            // The lock is kept while sending, so the small copy never arrives after the sharp one.
            let done = sharp_done.lock().unwrap_or_else(PoisonError::into_inner);
            for pixels in batch.into_iter().filter_map(|thumbnail| thumbnail.result.ok()).filter(|_| !*done) {
                events.send(Preview::Small(pixels.into()));
            }
        });
    };
    let result = thread::scope(|scope| {
        if details.len() >= SMALL_COPY_FROM {
            // Without a second thread there is only the sharp picture.
            let _ = thread::Builder::new().name("preview small".into()).spawn_scoped(scope, small);
        }
        let result = sharp();
        *sharp_done.lock().unwrap_or_else(PoisonError::into_inner) = true;
        result
    });
    result.map(Picture::from).map_err(|error| error.code())
}

fn text(path: &Path, columns: usize, cancel: &Cancel) -> Result<Preview, &'static str> {
    let Some(text) = OpenText::open(path).map_err(|error| error.code())? else { return Err("no_preview") };
    let rows = text.first_rows(columns, cancel).map_err(|error| error.code())?;
    Ok(Preview::Text(text, rows))
}

fn drawing(path: &Path) -> Result<Vec<u8>, &'static str> {
    let read = || -> Result<Vec<u8>, MediaError> {
        let file = PreviewFile::open(path)?;
        if file.size() > MAX_SVG {
            return Err(MediaError::TooLarge);
        }
        let mut bytes = vec![0; file.size() as usize];
        let got = file.read_at(0, &mut bytes).map_err(MediaError::from)?;
        bytes.truncate(got);
        // Packed drawings are not looked into, so what they point at could not be checked.
        if std::str::from_utf8(&bytes).is_err() {
            return Err(MediaError::NoCodec);
        }
        forget_other_files(&mut bytes);
        Ok(bytes)
    };
    read().map_err(|error| error.code())
}

/// Blanks every link except to parts of the drawing itself and to pictures inside it.
///
/// Drawing would otherwise open the named files, also from another computer.
fn forget_other_files(svg: &mut [u8]) {
    let mut at = 0;
    while let Some(found) = svg[at..].windows(4).position(|part| part == b"href") {
        at += found + 4;
        let skip = |mut from: usize| {
            while svg.get(from).is_some_and(u8::is_ascii_whitespace) {
                from += 1;
            }
            from
        };
        let equals = skip(at);
        if svg.get(equals) != Some(&b'=') {
            continue;
        }
        let quote = skip(equals + 1);
        let Some(mark @ (b'"' | b'\'')) = svg.get(quote).copied() else { continue };
        let start = quote + 1;
        let end = svg[start..].iter().position(|byte| *byte == mark).map_or(svg.len(), |length| start + length);
        let link = &mut svg[start..end];
        if !link.starts_with(b"#") && !link.starts_with(b"data:") {
            link.fill(b'#');
        }
        // Not after the link: a quote in a comment could make it seem to reach over a real one.
        at = start;
    }
}

#[cfg(test)]
#[path = "../../tests/unit/media/preview.rs"]
mod tests;
