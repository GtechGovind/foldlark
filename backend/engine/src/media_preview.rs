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
mod tests {
    use super::super::samples::*;
    use super::*;
    use std::{fs::OpenOptions, io::Write, os::windows::fs::OpenOptionsExt};

    fn all(folder: &TestFolder, path: &Path) -> Vec<Preview> {
        let job = folder.engine().media.preview(path.into(), 1000, 80).unwrap();
        std::iter::from_fn(|| job.next_blocking()).collect()
    }

    fn problem(folder: &TestFolder, path: &Path) -> &'static str {
        match all(folder, path).as_slice() {
            [Preview::Problem(code)] => code,
            _ => panic!("no problem found"),
        }
    }

    #[test]
    fn a_big_picture_ends_sharp_and_a_small_file_has_no_small_copy() {
        let folder = TestFolder::new();
        let big = folder.file("big.bmp", &bmp(3000, 1500, [1, 2, 3]));
        for _ in 0..2 {
            let shown = all(&folder, &big);
            let (last, before) = shown.split_last().unwrap();
            assert!(matches!(last, Preview::Sharp(picture) if (picture.width, picture.height) == (1000, 500)));
            assert!(before.len() <= 1);
            assert!(before.iter().all(|small| matches!(small, Preview::Small(picture) if picture.width == 256)));
        }
        let small = folder.file("small.bmp", &bmp(30, 20, [1, 2, 3]));
        assert!(matches!(all(&folder, &small).as_slice(), [Preview::Sharp(picture)] if picture.width == 30));
    }

    #[test]
    fn what_cannot_be_shown_has_a_reason() {
        let folder = TestFolder::new();
        assert_eq!(problem(&folder, &folder.path("gone.txt")), "not_found");
        assert_eq!(problem(&folder, &folder.path("")), "folder");
        assert_eq!(problem(&folder, &folder.file("a.bin", &[0, 1, 2, 3, 0, 0, 7])), "no_preview");
        assert_eq!(problem(&folder, &folder.file("a.jpg", b"no picture")), "damaged");
        assert_eq!(problem(&folder, &folder.file("a.svg", &[0x1F, 0x8B, 8, 0xFF])), "no_codec");

        let used = folder.path("used.txt");
        let _held = OpenOptions::new().write(true).create_new(true).share_mode(0).open(&used).unwrap();
        assert_eq!(problem(&folder, &used), "in_use");
    }

    #[test]
    fn a_file_only_in_the_cloud_is_never_read() {
        const OFFLINE: u32 = 0x1000;
        let folder = TestFolder::new();
        for name in ["a.txt", "a.bmp", "a.svg"] {
            let path = folder.path(name);
            let mut file = OpenOptions::new().write(true).create_new(true).attributes(OFFLINE).open(&path).unwrap();
            file.write_all(b"text").unwrap();
            drop(file);
            assert_eq!(problem(&folder, &path), "cloud_only", "{name}");
        }
    }

    #[test]
    fn the_file_can_be_deleted_while_it_is_shown() {
        let folder = TestFolder::new();
        let path = folder.file("a.txt", b"one\ntwo");
        let engine = folder.engine();
        let job = engine.media.preview(path.clone(), 1000, 80).unwrap();
        let Some(Preview::Text(text, rows)) = job.next_blocking() else { panic!("no text") };
        assert_eq!(rows.rows.len(), 2);
        fs::remove_file(&path).unwrap();
        assert!(!path.exists());
        let wanted = super::super::RowsWanted { position: 0, columns: 80, known: (0, 1) };
        assert_eq!(engine.media.rows(text, wanted).unwrap().next_blocking().unwrap().unwrap_err(), "not_found");
    }

    #[test]
    fn a_drawing_forgets_links_to_other_files() {
        let folder = TestFolder::new();
        let svg = r##"<svg><use href="#a"/><image xlink:href = '\\pc\a.png'/><image href="data:image/png;base64,AA"/>
            <image href="&x;"/><!-- href='# --><image href='\\pc\b.png'/><a href="unfinished"##;
        let path = folder.file("a.svg", svg.as_bytes());
        let shown = all(&folder, &path);
        let [Preview::Drawing(bytes)] = shown.as_slice() else { panic!("no drawing") };
        let expected = svg
            .replace(r"\\pc\a.png", "##########")
            .replace(r"\\pc\b.png", "##########")
            .replace("&x;", "###")
            .replace("unfinished", "##########");
        assert_eq!(std::str::from_utf8(bytes).unwrap(), expected);
    }
}
