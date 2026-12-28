//! Finds out what a file is and sends the first thing to show.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use backend_core::items::ItemKind;
use backend_core::navigation::is_remote;
use backend_system::{
    apps::is_on_network,
    media::{MediaError, PreviewFile, Wanted, load_far_picture, load_picture, load_thumbnails, saved_thumbnail},
    operations::OperationError,
};
use plugin_api::{Wish, archives::Part, remote::Progress};

use super::{
    JsonLine, Model, OpenMedia, OpenText, Pages, Parts, Picture, Rows, THUMBNAIL_EDGE, Table, is_picture, open,
};
use crate::{
    Cancel, Events,
    archives::{Contents, Fetch, is_archive},
    remote::copies::copy_of,
};

/// A smaller picture file opens so fast that a small copy first would only flicker.
const SMALL_COPY_FROM: u64 = 256 << 10;
/// From this size on, a picture on the network is read with progress.
const FAR_FROM: u64 = 1 << 20;
const PROGRESS_EVERY: Duration = Duration::from_millis(100);
/// Files in archives are taken out for a preview up to this size.
const MOST_TAKEN_OUT: u64 = 1 << 30;
/// Files on servers are copied here first, so a large one is only copied when the user opens it.
pub const MAX_FAR_PICTURE: u64 = 200 << 20;
const MAX_FAR_FILE: u64 = 20 << 20;
/// Drawings are read whole.
const MAX_SVG: u64 = 16 << 20;

/// What the window shows for a file.
pub enum Preview {
    /// A small copy to look at while the sharp picture is made.
    Small(Picture),
    Sharp(Picture),
    /// How much of a far away file is here, a few times a second.
    Progress {
        done: u64,
        total: u64,
    },
    /// An SVG drawing, drawn by the window in any size. It names no other files.
    Drawing(Vec<u8>),
    Text(OpenText, Rows),
    /// What is in an archive.
    Archive(Arc<Contents>),
    /// A PDF file or a font.
    Pages(Pages),
    /// All sizes of an icon, the largest first.
    Sizes(Vec<Picture>),
    Model(Model),
    Media(OpenMedia),
    /// Markdown, to be shown with its form. It names pictures and links that must not be followed unasked.
    Written(String),
    Table(Table),
    /// JSON.
    Tree(Vec<JsonLine>),
    /// A folder on this PC. [`super::Media::inside`] looks through it.
    Folder,
    /// It opens only with a password. [`super::Media::unlock`] takes it.
    Password {
        /// The one before did not fit.
        is_wrong: bool,
    },
    /// Nothing to show, with a short fixed reason.
    Problem(&'static str),
}

pub fn open(parts: &Parts, path: &Path, edge: u32, columns: usize, events: &Events<Preview>, cancel: &Cancel) {
    // A file in an archive is taken out first. The next look at it is quick.
    let taken_out = parts
        .archives
        .is_inside(path)
        .then(|| take_out(parts, path, &mut |done, total| _ = events.send(Preview::Progress { done, total }), cancel));
    let path = match &taken_out {
        Some(Ok(file)) => file,
        Some(Err(code)) => {
            if !cancel.is_stopped() {
                events.send(Preview::Problem(code));
            }
            return;
        }
        None => path,
    };
    if !is_remote(path) {
        return open_here(parts, path, edge, columns, events, cancel);
    }
    let most = if is_picture(path) { MAX_FAR_PICTURE } else { MAX_FAR_FILE };
    let mut progress = |now: Progress| {
        _ = events.send(Preview::Progress { done: now.bytes_done, total: now.bytes_total });
    };
    match copy_of(path, most, &|| Wish::stop_if(cancel.is_stopped()), &mut progress) {
        Ok(copy) => open_here(parts, &copy, edge, columns, events, cancel),
        Err(OperationError::Cancelled) => {}
        Err(error) => _ = events.send(Preview::Problem(error.code())),
    }
}

fn open_here(parts: &Parts, path: &Path, edge: u32, columns: usize, events: &Events<Preview>, cancel: &Cancel) {
    let result = match fs::metadata(path) {
        Err(error) => Err(MediaError::from(error).code()),
        Ok(details) if details.is_dir() => Ok(Preview::Folder),
        Ok(_) if is_archive(path) => parts.archives.contents(path, &|| cancel.is_stopped()).map(Preview::Archive),
        Ok(_) if is_drawing(path) => drawing(path).map(Preview::Drawing),
        Ok(_) if let Some(shown) = viewed(parts, path, cancel) => shown,
        Ok(details) if is_picture(path) && details.len() >= FAR_FROM && is_on_network(path) => {
            far_picture(parts, path, &details, edge, events, cancel).map(Preview::Sharp)
        }
        Ok(details) if is_picture(path) => picture(parts, path, &details, edge, events, cancel).map(Preview::Sharp),
        Ok(_) => match open::formatted(path) {
            Ok(Some(shown)) => Ok(shown),
            Ok(None) => match parts.extensions.view(path, edge, columns, cancel) {
                Some(shown) => Ok(shown),
                None => text(path, columns, cancel),
            },
            Err(error) => Err(error.code()),
        },
    };
    if !cancel.is_stopped() {
        events.send(result.unwrap_or_else(Preview::Problem));
    }
}

fn take_out(
    parts: &Parts,
    path: &Path,
    on_progress: &mut dyn FnMut(u64, u64),
    cancel: &Cancel,
) -> Result<PathBuf, &'static str> {
    let stopped = || cancel.is_stopped();
    let place = parts.archives.locate(path, false, &stopped)?;
    let contents = parts.archives.contents(&place.file, &stopped)?;
    match contents.item(&place.inside) {
        None => return Err("not_found"),
        Some(item) if item.kind == ItemKind::Folder => return Err("folder"),
        // Someone who only looks does not expect the drive to fill.
        Some(item) if item.size > MOST_TAKEN_OUT => return Err("packed_too_large"),
        Some(_) => {}
    }
    let mut on_part = |part| {
        if let Part::Progress(now) = part {
            on_progress(now.bytes_done, now.bytes_total);
        }
    };
    let names = std::slice::from_ref(&place.inside);
    parts
        .archives
        .fetch(&place, names, Fetch::default(), &|| Wish::stop_if(stopped()), &mut on_part)
        .map(|mut files| files.swap_remove(0))
}

/// Files that the locked program shows. Icons are shown without it too.
fn viewed(parts: &Parts, path: &Path, cancel: &Cancel) -> Option<Result<Preview, &'static str>> {
    open::viewed(parts, path, None, cancel).filter(|shown| shown.is_ok() || !is_picture(path))
}

/// The first thing to see of a file, for a small place.
pub fn first_look(
    parts: &Parts,
    path: &Path,
    edge: u32,
    columns: usize,
    cancel: &Cancel,
) -> Result<Preview, &'static str> {
    if is_remote(path) {
        let copy = copy_of(path, MAX_FAR_PICTURE, &|| Wish::stop_if(cancel.is_stopped()), &mut |_| ())
            .map_err(|error| error.code())?;
        return first_look(parts, &copy, edge, columns, cancel);
    }
    let taken_out = parts.archives.is_inside(path).then(|| take_out(parts, path, &mut |_, _| (), cancel));
    let taken_out = taken_out.transpose()?;
    let path = taken_out.as_deref().unwrap_or(path);
    if is_drawing(path) {
        return drawing(path).map(Preview::Drawing);
    }
    if let Some(picture) = open::first_look(parts, path, edge, cancel) {
        return picture.map(Preview::Sharp);
    }
    if is_picture(path) {
        let picture = load_picture(path, edge, &|| cancel.is_stopped());
        return picture.map(|picture| Preview::Sharp(picture.into())).map_err(|error| error.code());
    }
    text(path, columns, cancel)
}

/// The sharp picture of a file on the network. Making a small copy would read the file twice, so it is only
/// shown when it was made before.
fn far_picture(
    parts: &Parts,
    path: &Path,
    details: &fs::Metadata,
    edge: u32,
    events: &Events<Preview>,
    cancel: &Cancel,
) -> Result<Picture, &'static str> {
    let total = details.len();
    let wanted = Wanted { path: path.into(), size: total, modified: details.modified().ok() };
    if let Some(small) = parts.saved().ok().and_then(|saved| saved_thumbnail(&wanted, THUMBNAIL_EDGE, saved)) {
        events.send(Preview::Small(small.into()));
    }
    let mut last = Instant::now();
    let mut progress = |done| {
        if last.elapsed() >= PROGRESS_EVERY {
            last = Instant::now();
            events.send(Preview::Progress { done, total });
        }
    };
    load_far_picture(path, edge, &|| cancel.is_stopped(), &mut progress)
        .map(Picture::from)
        .map_err(|error| error.code())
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
        // The archive may have a password, so what was taken out of it must not stay behind as a small copy.
        let is_taken_out = path.starts_with(parts.shared.data.join("archives"));
        if details.len() >= SMALL_COPY_FROM && !is_taken_out {
            // Without a second thread there is only the sharp picture.
            let _ = thread::Builder::new().name("preview small".into()).spawn_scoped(scope, small);
        }
        let result = sharp();
        *sharp_done.lock().unwrap_or_else(PoisonError::into_inner) = true;
        result
    });
    result.map(Picture::from).map_err(|error| error.code())
}

pub(crate) fn text(path: &Path, columns: usize, cancel: &Cancel) -> Result<Preview, &'static str> {
    let Some(text) = OpenText::open(path).map_err(|error| error.code())? else { return Err("no_preview") };
    let rows = text.first_rows(columns, cancel).map_err(|error| error.code())?;
    Ok(Preview::Text(text, rows))
}

pub fn is_drawing(path: &Path) -> bool {
    path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("svg"))
}

pub fn drawing(path: &Path) -> Result<Vec<u8>, &'static str> {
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
