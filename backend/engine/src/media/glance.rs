//! One quick look at an item, for a card or a side panel: its picture or its first lines.

use std::{fs, io, path::Path, path::PathBuf, sync::Arc};

use backend_core::navigation::is_remote;
use backend_system::media::load_thumbnails;

use super::{
    Media, OpenText, Parts, Picture, SystemWanted, is_picture, is_viewed,
    open::first_look,
    preview::{drawing, is_drawing},
};
use plugin_api::Wish;

use crate::{Cancel, Running, remote::copies::copy_of};

/// A larger file on a server is not copied for a quick look.
const MOST_FAR: u64 = 2 << 20;
/// Names looked at to see whether a folder is one of pictures.
const LOOK_AT: usize = 200;

/// What stands for an item. Nothing is sent when its icon says as much.
#[derive(Clone, Debug)]
pub enum Glance {
    Picture(Picture),
    /// The bytes of an SVG, which only the frontend can draw.
    Drawing(Vec<u8>),
    /// The beginning of a text, cut into rows.
    Text(Vec<Arc<str>>),
}

impl Media {
    /// A picture that fits `edge` pixels, or at most `rows` rows of `columns` letters.
    ///
    /// A folder of pictures shows its first one. Files that are only in the cloud are not read.
    pub fn glance(&self, path: PathBuf, edge: u32, columns: usize, rows: usize) -> io::Result<Running<Glance>> {
        let parts = self.0.clone();
        Running::start("glance", move |events, cancel| {
            if let Some(found) = look(&parts, &path, edge, columns, rows, cancel) {
                events.send(found);
            }
        })
    }
}

fn look(parts: &Parts, path: &Path, edge: u32, columns: usize, rows: usize, cancel: &Cancel) -> Option<Glance> {
    if is_remote(path) {
        let copy = copy_of(path, MOST_FAR, &|| Wish::stop_if(cancel.is_stopped()), &mut |_| {}).ok()?;
        return look(parts, &copy, edge, columns, rows, cancel);
    }
    if fs::metadata(path).ok()?.is_dir() {
        let names = fs::read_dir(path).ok()?.take(LOOK_AT).take_while(|_| !cancel.is_stopped());
        let names: Vec<_> = names.filter_map(|entry| Some(entry.ok()?.path())).collect();
        let pictures: Vec<_> = names.iter().filter(|path| is_picture(path)).collect();
        // One picture says nothing about a mixed folder, and it may be a private one, such as a scanned letter.
        let first = pictures.first().filter(|_| pictures.len() * 2 > names.len())?;
        return picture(parts, first, edge, cancel);
    }
    if is_viewed(path) {
        // Many cards at once must not all unpack their files at the same time.
        let _turn = parts.picture_slots.take(cancel)?;
        if let Some(picture) = first_look(parts, path, edge, cancel) {
            return picture.ok().map(Glance::Picture);
        }
    }
    if is_picture(path) {
        return picture(parts, path, edge, cancel);
    }
    if is_drawing(path) {
        return drawing(path).ok().map(Glance::Drawing);
    }
    let text = OpenText::open(path).ok()??.first_rows(columns, cancel).ok()?;
    let rows: Vec<_> = text.rows.into_iter().take(rows).map(|row| row.text).collect();
    rows.iter().any(|row| !row.trim().is_empty()).then_some(Glance::Text(rows))
}

/// From the saved small pictures, or made and saved now.
fn picture(parts: &Parts, path: &Path, edge: u32, cancel: &Cancel) -> Option<Glance> {
    let details = fs::metadata(path).ok()?;
    let _turn = parts.picture_slots.take(cancel)?;
    let wanted = [SystemWanted { path: path.into(), size: details.len(), modified: details.modified().ok() }];
    let mut found = None;
    load_thumbnails(&wanted, edge, parts.saved().ok()?, &|| cancel.is_stopped(), &mut |batch| {
        found = batch.into_iter().find_map(|thumbnail| thumbnail.result.ok());
    });
    found.map(|pixels| Glance::Picture(pixels.into()))
}

#[cfg(test)]
#[path = "../../tests/unit/media/glance.rs"]
mod tests;
