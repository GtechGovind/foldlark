//! Thumbnails, icons and previews.

mod closer;
mod facts;
mod glance;
mod looks;
mod open;
mod output;
mod page;
mod pictures;
mod player;
mod preview;
#[cfg(test)]
#[path = "../../tests/unit/media/samples.rs"]
mod samples;
mod text;
mod viewer;

use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::SystemTime,
};

use backend_core::navigation::is_remote;
use backend_system::{
    folders::Rgb,
    media::{Pixels, ThumbnailCache, Wanted as SystemWanted},
};

use plugin_api::{Plugin, Wish};

use crate::{Running, Shared, archives::Archives, extensions::Extensions, remote::copies::copy_of};
use pictures::Slots;
use preview::MAX_FAR_PICTURE;

pub use closer::{Bytes, Inside, NewFile, PictureText, Sheet};
pub use facts::PictureFacts;
pub use glance::Glance;
pub use looks::{Badge, Look, LookWanted};
pub use open::{FIRST_VIEW, Model, OpenMedia, Pages, is_viewed};
pub use player::{PlayEvent, Player};
pub use preview::Preview;
pub(crate) use preview::text as preview_text;
pub use text::{OpenText, Row, Rows, RowsWanted};
pub use viewer::Playable;

pub use backend_core::preview::{JsonLine, JsonValue, Table};
pub use plugin_api::viewer::{Found, Line, View};

/// Longest side of the saved small pictures. Lists that ask for this size share them with the preview.
pub const THUMBNAIL_EDGE: u32 = 256;
/// Saved small pictures together. The oldest are removed first.
const SAVED_LIMIT: u64 = 256 << 20;
/// Pictures made at once, for all lists together.
const PICTURE_WORKERS: usize = 3;
/// Icons have their own, so they never wait behind large photos.
const ICON_WORKERS: usize = 2;

/// What Windows can show as a picture. RAW, HEIC and AVIF need the matching Windows extension.
const PICTURE_ENDINGS: [&str; 41] = [
    "jpg", "jpeg", "jfif", "png", "gif", "bmp", "dib", "tif", "tiff", "webp", "heic", "heif", "avif", "ico", "jxr",
    "3fr", "arw", "bay", "cr2", "cr3", "crw", "dcr", "dng", "erf", "iiq", "k25", "kdc", "mef", "mos", "mrw", "nef",
    "nrw", "orf", "pef", "raf", "raw", "rw2", "rwl", "sr2", "srw", "x3f",
];

/// Pixels to draw: 4 bytes each, blue, green, red, alpha, as GPUI wants them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl From<Pixels> for Picture {
    fn from(from: Pixels) -> Self {
        let mut pixels = from.rgba;
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        Self { width: from.width, height: from.height, pixels }
    }
}

/// A picture that a plugin sent, once its size was checked.
impl From<plugin_api::shell::Image> for Picture {
    fn from(from: plugin_api::shell::Image) -> Self {
        Pixels { width: from.width, height: from.height, rgba: from.rgba }.into()
    }
}

/// A file whose picture is wanted. Size and date find the saved copy again.
#[derive(Clone, Debug)]
pub struct Wanted {
    /// Given back with the answer, such as the item's position.
    pub id: usize,
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// Pictures and file contents.
#[derive(Clone)]
pub struct Media(Arc<Parts>);

struct Parts {
    shared: Shared,
    archives: Archives,
    extensions: Extensions,
    saved: OnceLock<ThumbnailCache>,
    picture_slots: Slots,
    icon_slots: Slots,
    others: looks::Others,
    /// Draws pages, which takes long. The one for icons does not wait for it.
    pages: Plugin,
    viewer: Arc<viewer::Viewer>,
}

impl Media {
    pub(crate) fn new(shared: &Shared, archives: &Archives, extensions: &Extensions) -> Self {
        Self(Arc::new(Parts {
            shared: shared.clone(),
            archives: archives.clone(),
            extensions: extensions.clone(),
            saved: OnceLock::new(),
            picture_slots: Slots::new(PICTURE_WORKERS),
            icon_slots: Slots::new(ICON_WORKERS),
            others: looks::Others::new(shared),
            pages: Plugin::new("shell-host", &shared.data),
            viewer: Arc::new(viewer::Viewer::new(shared)),
        }))
    }

    /// Thumbnails that fit `edge` pixels, about in the order asked for. Files without one are left out.
    ///
    /// Drop the job when the items scroll away.
    pub fn thumbnails(&self, wanted: Vec<Wanted>, edge: u32) -> io::Result<Running<(usize, Picture)>> {
        let parts = self.0.clone();
        Running::start("thumbnails", move |events, cancel| {
            pictures::thumbnails(&parts, wanted, edge, events, cancel);
        })
    }

    /// The Windows icon of each path, fitting `edge` pixels.
    pub fn icons(&self, wanted: Vec<(usize, PathBuf)>, edge: u32) -> io::Result<Running<(usize, Picture)>> {
        let parts = self.0.clone();
        Running::start("icons", move |events, cancel| {
            pictures::icons(&parts.icon_slots, &wanted, edge, events, cancel);
        })
    }

    /// What other installed programs have for these files: icons, small pictures and badges. A file can have many
    /// answers or none. They run outside of the app, so nothing comes when that program is missing.
    ///
    /// Drop the job when the items scroll away.
    pub fn looks(&self, wanted: Vec<LookWanted>, edge: u32) -> io::Result<Running<(usize, Look)>> {
        let parts = self.0.clone();
        Running::start("looks", move |events, cancel| looks::looks(&parts, wanted, edge, events, cancel))
    }

    /// Opens a file for preview: pictures fit `edge` pixels, and text is cut into rows of `columns` letters.
    pub fn preview(&self, path: PathBuf, edge: u32, columns: usize) -> io::Result<Running<Preview>> {
        let parts = self.0.clone();
        Running::start("preview", move |events, cancel| preview::open(&parts, &path, edge, columns, events, cancel))
    }

    /// What the preview program of another installed app, such as Office, draws for a file. It comes again each time
    /// more of it is finished. Ask after [`Self::preview`] said `no_preview`. An error is a short fixed reason.
    pub fn page_by_others(
        &self,
        path: PathBuf,
        width: u32,
        height: u32,
    ) -> io::Result<Running<Result<Picture, &'static str>>> {
        let parts = self.0.clone();
        Running::start("preview page", move |events, cancel| match parts.on_disk(path, &|| cancel.is_stopped()) {
            Ok(file) => page::open(&parts.pages, file, (width, height), events, cancel),
            Err(code) => _ = events.send(Err(code)),
        })
    }

    /// The icons of folders that got one of their own. The others are left out.
    pub fn folder_icons(&self, wanted: Vec<(usize, PathBuf)>, edge: u32) -> io::Result<Running<(usize, Picture)>> {
        let parts = self.0.clone();
        Running::start("folder icons", move |events, cancel| {
            pictures::folder_icons(&parts.icon_slots, &wanted, edge, events, cancel);
        })
    }

    /// Where the icon for a folder in these colours is kept.
    pub fn colored_folder_file(&self, back: Rgb, front: Rgb) -> PathBuf {
        backend_system::folders::colored_folder_file(&self.icon_store(), back, front)
    }

    /// Makes that icon, if it is not there yet. Sends where it is, or `None` when it cannot be saved.
    pub fn colored_folder(&self, back: Rgb, front: Rgb) -> io::Result<Running<Option<PathBuf>>> {
        let store = self.icon_store();
        Running::start("folder colour", move |events, _| {
            events.send(backend_system::folders::colored_folder(&store, back, front).ok());
        })
    }

    fn icon_store(&self) -> PathBuf {
        self.0.shared.icons.to_path_buf()
    }

    /// Opens a file that is protected with a password. The password is only kept in memory, and only as long as
    /// the file is shown.
    pub fn unlock(&self, path: PathBuf, password: String) -> io::Result<Running<Preview>> {
        let parts = self.0.clone();
        Running::start("preview unlock", move |events, cancel| {
            let shown = parts.on_disk(path, &|| cancel.is_stopped());
            let shown =
                shown.and_then(|path| open::viewed(&parts, &path, Some(password), cancel).unwrap_or(Err("no_preview")));
            events.send(shown.unwrap_or_else(Preview::Problem));
        })
    }

    /// The first thing to see of a file, for a small place: a picture, a drawing or text.
    pub fn first_look(&self, path: PathBuf, edge: u32, columns: usize) -> io::Result<Running<Preview>> {
        let parts = self.0.clone();
        Running::start("first look", move |events, cancel| {
            events.send(preview::first_look(&parts, &path, edge, columns, cancel).unwrap_or_else(Preview::Problem));
        })
    }

    /// Draws a page, `width` pixels wide. An error is a short fixed reason.
    pub fn page(&self, of: &Pages, page: usize, width: u32) -> io::Result<Running<Result<Picture, &'static str>>> {
        let (file, shape) = (of.file.clone(), of.sizes.get(page).map_or(1., |(width, height)| height / width));
        Running::start("preview page", move |events, cancel| {
            events.send(file.page(page as u32, width, shape, cancel));
        })
    }

    /// The letters of a page and where they are, for selecting them. A page that is only a picture has none.
    pub fn letters(&self, of: &Pages, page: usize) -> io::Result<Running<Vec<Line>>> {
        let file = of.file.clone();
        Running::start("preview letters", move |events, cancel| {
            events.send(file.letters(page as u32, cancel).unwrap_or_default());
        })
    }

    /// Each page that has `words`, in order. Large and small letters are the same.
    pub fn find(&self, of: &Pages, words: String) -> io::Result<Running<Found>> {
        let file = of.file.clone();
        Running::start("preview find", move |events, cancel| {
            // Without an answer there is nothing more to find.
            let _ = file.find(&words, &mut |found| _ = events.send(found), cancel);
        })
    }

    /// Draws a model as it is seen from `view`. An error is a short fixed reason.
    pub fn model(
        &self,
        of: &Model,
        view: View,
        size: (u32, u32),
    ) -> io::Result<Running<Result<Picture, &'static str>>> {
        let file = of.file.clone();
        Running::start("preview model", move |events, cancel| {
            events.send(file.model(view, size, cancel));
        })
    }

    /// Gets a sound or a video ready, paused at its beginning. Pictures fit `size` pixels.
    pub fn play(&self, media: &OpenMedia, size: (u32, u32), volume: f32) -> io::Result<(Player, Running<PlayEvent>)> {
        player::start(media, size, volume)
    }

    /// A picture again with more pixels, for zooming in. An error is a short fixed reason.
    pub fn picture(&self, path: PathBuf, edge: u32) -> io::Result<Running<Result<Picture, &'static str>>> {
        let parts = self.0.clone();
        Running::start("preview picture", move |events, cancel| {
            let stopped = || cancel.is_stopped();
            let load = |file: PathBuf| {
                let picture = backend_system::media::load_picture(&file, edge, &stopped);
                picture.map(Picture::from).map_err(|error| error.code())
            };
            events.send(parts.on_disk(path, &stopped).and_then(load));
        })
    }

    /// The rows of a text around one place. Reads only that part. An error is a short fixed reason.
    pub fn rows(&self, text: OpenText, wanted: RowsWanted) -> io::Result<Running<Result<Rows, &'static str>>> {
        Running::start("preview text", move |events, cancel| {
            events.send(text.rows(&wanted, cancel).map_err(|error| error.code()));
        })
    }
}

impl Parts {
    /// The file itself, or for one in an archive or on a server the copy that the preview has made already.
    fn on_disk(&self, path: PathBuf, stopped: &dyn Fn() -> bool) -> Result<PathBuf, &'static str> {
        if is_remote(&path) {
            return copy_of(&path, MAX_FAR_PICTURE, &|| Wish::stop_if(stopped()), &mut |_| ())
                .map_err(|error| error.code());
        }
        if !self.archives.is_inside(&path) {
            return Ok(path);
        }
        let place = self.archives.locate(&path, false, stopped)?;
        self.archives.fetch_one(&place, &place.inside, false, stopped)
    }

    /// Opened by the first worker that needs it, because it looks through the folder.
    fn saved(&self) -> io::Result<&ThumbnailCache> {
        if let Some(saved) = self.saved.get() {
            return Ok(saved);
        }
        let opened = ThumbnailCache::open(&self.shared.data.join("thumbnails"), SAVED_LIMIT)?;
        Ok(self.saved.get_or_init(|| opened))
    }
}

/// Whether the name says that this is a picture that may have a thumbnail.
pub fn is_picture(path: &Path) -> bool {
    path.extension().is_some_and(|ending| PICTURE_ENDINGS.iter().any(|known| ending.eq_ignore_ascii_case(known)))
}
