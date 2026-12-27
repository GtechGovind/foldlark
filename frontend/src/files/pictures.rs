//! Thumbnails and Windows icons of the rows on screen. The others are not loaded, and forgotten when they leave.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
    time::{Duration, SystemTime},
};

use backend_engine::{
    Running,
    files::Rows,
    media::{Picture, Wanted},
};
use gpui::{App, AppContext, Context, Image, ImageFormat, RenderImage, Task, Window};

use super::{FolderView, words::Kind};
use crate::app::Backend;

/// Scrolling asks for pictures at most this often.
const WAIT: Duration = Duration::from_millis(40);
/// Sizes to load, in screen pixels, so zooming a little does not load everything again.
const EDGES: [u32; 5] = [32, 64, 128, 256, 512];
/// How large icons are in the rows.
pub const ROW_ICON: f32 = 22.;

#[derive(Default)]
pub struct Pictures {
    /// By `picture_name`, which stays when items move to other positions.
    loaded: HashMap<String, Loaded>,
    /// The rows drawn last.
    on_screen: Range<usize>,
    /// What the pictures were last loaded for.
    done_for: Option<(Range<usize>, u32)>,
    timer: Option<Task<()>>,
    /// Dropping them stops loading what scrolled away.
    readers: Vec<Task<()>>,
}

struct Loaded {
    /// `None` when it has no picture, so nobody asks again.
    image: Option<Arc<RenderImage>>,
    size: u64,
    modified: Option<SystemTime>,
    edge: u32,
}

impl Pictures {
    pub fn get(&self, name: &str) -> Option<Arc<RenderImage>> {
        self.loaded.get(name)?.image.clone()
    }

    /// The next frame looks again at what is needed.
    pub fn rows_changed(&mut self) {
        self.done_for = None;
    }

    /// Forgets every picture and frees its memory on the graphics card.
    pub fn clear(&mut self, window: Option<&mut Window>, cx: &mut App) {
        let loaded = std::mem::take(self).loaded;
        free(loaded.into_values().filter_map(|loaded| loaded.image), window, cx);
    }
}

fn free(images: impl Iterator<Item = Arc<RenderImage>>, mut window: Option<&mut Window>, cx: &mut App) {
    for image in images {
        cx.drop_image(image, window.as_deref_mut());
    }
}

impl FolderView {
    /// Call it with the rows of every frame.
    pub(super) fn drawn(&mut self, rows: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.pictures.on_screen = rows;
        let needed = (self.pictures.on_screen.clone(), self.edge(window));
        if self.pictures.timer.is_none() && self.pictures.done_for.as_ref() != Some(&needed) {
            self.pictures.timer = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(WAIT).await;
                // The pane may be closed by now.
                let _ = this.update_in(cx, |this, window, cx| this.load_pictures(window, cx));
            }));
        }
    }

    fn edge(&self, window: &Window) -> u32 {
        let wanted = (self.icons.unwrap_or(ROW_ICON) * window.scale_factor()) as u32;
        EDGES.into_iter().find(|&edge| edge >= wanted).unwrap_or(512)
    }

    fn load_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pictures.timer = None;
        let (rows, edge) = (self.pictures.on_screen.clone(), self.edge(window));
        if self.pictures.done_for.as_ref() == Some(&(rows.clone(), edge)) {
            return;
        }
        self.pictures.done_for = Some((rows.clone(), edge));
        self.pictures.readers.clear();

        // One screen more on each side, so a small scroll back finds them again.
        let (count, screen) = (self.rows.visible.len(), rows.len());
        let near = rows.start.saturating_sub(screen).min(count)..(rows.end + screen).min(count);
        let names: HashSet<&str> =
            self.rows.visible[near.clone()].iter().map(|&item| picture_name(&self.rows, item)).collect();
        let far = self.pictures.loaded.extract_if(|name, _| !names.contains(name.as_str()));
        let far: Vec<_> = far.filter_map(|(_, loaded)| loaded.image).collect();
        free(far.into_iter(), Some(window), cx);

        let (mut thumbnails, mut icons) = (Vec::new(), Vec::new());
        // What is on screen comes first, then what comes next when scrolling on.
        for row in rows.start.min(count)..near.end {
            let item = self.rows.visible[row];
            let Some(path) = self.path(item) else { continue };
            let name = picture_name(&self.rows, item);
            let item = &self.rows.items[item];
            let is_loaded = self.pictures.loaded.get(name).is_some_and(|loaded| {
                loaded.edge == edge && loaded.size == item.size && loaded.modified == item.modified
            });
            // Reading a file that is only in the cloud would download it.
            if is_loaded || item.cloud_only {
                continue;
            }
            let kind = Kind::of(item);
            let wanted = Loaded { image: None, size: item.size, modified: item.modified, edge };
            if kind == Kind::Other {
                icons.push((path, name.to_owned(), wanted));
            } else if self.icons.is_some() && kind.has_thumbnail() {
                thumbnails.push((path, name.to_owned(), wanted));
            }
        }

        let media = Backend::engine(cx).media;
        let mut asked = Vec::new();
        if !thumbnails.is_empty() {
            let wanted = thumbnails.iter().enumerate().map(|(id, (path, _, loaded))| Wanted {
                id,
                path: path.clone(),
                size: loaded.size,
                modified: loaded.modified,
            });
            asked.push((media.thumbnails(wanted.collect(), edge), thumbnails));
        }
        if !icons.is_empty() {
            let wanted = icons.iter().enumerate().map(|(id, (path, ..))| (id, path.clone()));
            asked.push((media.icons(wanted.collect(), edge), icons));
        }
        for (running, items) in asked {
            // Without a worker the drawn icons stay, which is what a missing picture shows too.
            if let Ok(running) = running {
                let items = items.into_iter().map(|(_, name, loaded)| (name, loaded)).collect();
                let reader = self.read_pictures(running, items, window, cx);
                self.pictures.readers.push(reader);
            }
        }
    }

    fn read_pictures(
        &self,
        running: Running<(usize, Picture)>,
        items: Vec<(String, Loaded)>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Task<()> {
        let svg = cx.svg_renderer();
        cx.spawn_in(window, async move |this, cx| {
            let mut items: Vec<Option<(String, Loaded)>> = items.into_iter().map(Some).collect();
            while let Some((id, picture)) = running.next().await {
                let svg = svg.clone();
                let image = cx.background_spawn(async move { bitmap(picture).to_image_data(svg).ok() }).await;
                let Some((name, loaded)) = items.get_mut(id).and_then(Option::take) else { continue };
                let loaded = Loaded { image, ..loaded };
                if this.update_in(cx, |this, window, cx| this.keep_picture(name, loaded, window, cx)).is_err() {
                    return;
                }
            }
            // The rest has no picture. The pane may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                for (name, loaded) in items.into_iter().flatten() {
                    this.keep_picture(name, loaded, window, cx);
                }
            });
        })
    }

    fn keep_picture(&mut self, name: String, loaded: Loaded, window: &mut Window, cx: &mut Context<Self>) {
        let old = self.pictures.loaded.insert(name, loaded);
        free(old.and_then(|old| old.image).into_iter(), Some(window), cx);
        cx.notify();
    }
}

/// Names may repeat in the Recycle Bin, but not the files inside it.
pub fn picture_name(rows: &Rows, item: usize) -> &str {
    let in_bin = rows.bin.get(item).and_then(|place| place.path.to_str());
    in_bin.unwrap_or(&rows.items[item].name)
}

/// Wraps the pixels as a picture file, the only way GPUI takes them without another library.
fn bitmap(picture: Picture) -> Image {
    const HEADERS: u32 = 14 + 108;
    let size = HEADERS + picture.pixels.len() as u32;
    let mut file = Vec::with_capacity(size as usize);
    let mut number = |number: u32| file.extend(number.to_le_bytes());
    // The first number is written without its first two bytes, because the file starts with "BM".
    number(u32::from_le_bytes([0, 0, b'B', b'M']));
    [size, 0, HEADERS, 108, picture.width, picture.height.wrapping_neg()].into_iter().for_each(&mut number);
    // One plane, 32 bits for each pixel, and where red, green, blue and alpha are in them.
    [1 | 32 << 16, 3, picture.pixels.len() as u32, 0, 0, 0, 0].into_iter().for_each(&mut number);
    [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000, u32::from_be_bytes(*b"sRGB")]
        .into_iter()
        .for_each(&mut number);
    // Colour details that sRGB leaves unused.
    (0..12).for_each(|_| number(0));
    file.drain(..2);
    file.extend(picture.pixels);
    Image::from_bytes(ImageFormat::Bmp, file)
}

#[cfg(test)]
impl FolderView {
    pub(super) fn loaded_pictures(&self) -> Vec<&str> {
        let mut names: Vec<_> = self.pictures.loaded.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn pixels_keep_their_place_and_colour(cx: &mut gpui::TestAppContext) {
        // Two rows of one pixel: solid blue, then half see-through red.
        let pixels = vec![255, 0, 0, 255, 0, 0, 255, 128];
        let image = bitmap(Picture { width: 1, height: 2, pixels: pixels.clone() });
        let image = image.to_image_data(cx.update(|cx| cx.svg_renderer())).unwrap();
        assert_eq!(image.size(0), gpui::size(1.into(), 2.into()));
        assert_eq!(image.as_bytes(0), Some(pixels.as_slice()));
    }
}
