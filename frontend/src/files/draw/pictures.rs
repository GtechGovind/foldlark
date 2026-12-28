//! Thumbnails and Windows icons of the rows on screen. The others are not loaded, and forgotten when they leave.
//!
//! Files of an unknown kind share one icon for each ending, in all panes.

use std::{
    collections::{HashMap, HashSet, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    ops::Range,
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime},
};

use backend_core::items::{Item, ItemPath};
use backend_engine::{
    Running,
    files::Rows,
    media::{Picture, Wanted},
};
use gpui::{App, Context, Global, RenderImage, Task, Window};

use crate::files::{FolderView, draw::others::Others, sizes::ROW_ICON, words::Kind};
use crate::{app::Backend, preview::to_image};

/// Scrolling asks for pictures at most this often.
const WAIT: Duration = Duration::from_millis(40);
/// Sizes to load, in screen pixels, so zooming a little does not load everything again.
const EDGES: [u32; 5] = [32, 64, 128, 256, 512];
/// Endings of files that each have an icon of their own.
const OWN_ICON: [&str; 9] = ["ani", "appref-ms", "cur", "exe", "ico", "lnk", "msi", "scr", "url"];

#[derive(Default)]
pub struct Pictures {
    /// By `picture_key`, which stays when items move to other positions.
    loaded: HashMap<u64, Loaded>,
    /// The rows drawn last.
    on_screen: Range<usize>,
    /// What the pictures were last loaded for.
    done_for: Option<(Range<usize>, u32)>,
    timer: Option<Task<()>>,
    /// Dropping them stops loading what scrolled away.
    readers: Vec<Task<()>>,
    /// What other programs have for them, also by `picture_name`.
    pub(super) others: Others,
}

#[derive(Clone)]
struct Loaded {
    found: Found,
    size: u64,
    modified: Option<SystemTime>,
    edge: u32,
}

/// What is known about the picture of a file.
#[derive(Clone)]
pub enum Found {
    NotAsked,
    Coming,
    /// It has none, so nobody asks again.
    Nothing,
    /// An icon, or a small picture of a file that is one.
    Picture(Arc<RenderImage>),
    /// What is inside a file, from another program.
    Inside(Arc<RenderImage>),
}

impl Found {
    pub fn image(self) -> Option<Arc<RenderImage>> {
        if let Self::Picture(image) | Self::Inside(image) = self { Some(image) } else { None }
    }
}

/// The icon of each ending and size. There are few, so they stay.
#[derive(Default)]
struct SharedIcons(HashMap<(String, u32), Found>);

impl Global for SharedIcons {}

impl Pictures {
    pub fn get(&self, key: u64) -> Found {
        self.loaded.get(&key).map_or(Found::NotAsked, |loaded| loaded.found.clone())
    }

    /// The next frame looks again at what is needed.
    pub fn rows_changed(&mut self) {
        self.done_for = None;
    }

    /// Forgets every picture and frees its memory on the graphics card.
    pub fn clear(&mut self, window: Option<&mut Window>, cx: &mut App) {
        let old = std::mem::take(self);
        let loaded = old.loaded.into_values().filter_map(|loaded| loaded.found.image());
        free(loaded.chain(old.others.into_images()), window, cx);
    }
}

pub(super) fn free(images: impl Iterator<Item = Arc<RenderImage>>, mut window: Option<&mut Window>, cx: &mut App) {
    for image in images {
        cx.drop_image(image, window.as_deref_mut());
    }
}

impl FolderView {
    /// Call it with the rows of every frame.
    pub(in crate::files) fn drawn(&mut self, rows: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.pictures.on_screen = rows;
        let needed = (self.pictures.on_screen.clone(), self.pixels(window));
        if self.pictures.timer.is_none() && self.pictures.done_for.as_ref() != Some(&needed) {
            self.pictures.timer = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(WAIT).await;
                // The pane may be closed by now.
                let _ = this.update_in(cx, |this, window, cx| this.load_pictures(window, cx));
            }));
        }
    }

    /// The picture or icon to draw for this item now.
    pub(in crate::files) fn found(&self, position: usize, window: &Window, cx: &App) -> Found {
        let item = &self.rows.items[position];
        if let Some(found) = self.pictures.others.found(picture_key(&self.rows, position)) {
            return found;
        }
        if let Some(ending) = shared_ending(item) {
            let icons = cx.try_global::<SharedIcons>();
            let icon = icons.and_then(|icons| icons.0.get(&(ending, self.pixels(window))));
            return icon.cloned().unwrap_or(Found::NotAsked);
        }
        self.pictures.get(picture_key(&self.rows, position))
    }

    /// How large pictures have to be for this screen.
    fn pixels(&self, window: &Window) -> u32 {
        let wanted = self.grid().map_or(ROW_ICON, |tile| tile.thumbnail.0) * window.scale_factor();
        EDGES.into_iter().find(|&edge| edge >= wanted as u32).unwrap_or(512)
    }

    fn load_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pictures.timer = None;
        let (rows, edge) = (self.pictures.on_screen.clone(), self.pixels(window));
        if self.pictures.done_for.as_ref() == Some(&(rows.clone(), edge)) {
            return;
        }
        self.pictures.done_for = Some((rows.clone(), edge));
        self.pictures.readers.clear();
        // Those that were on their way have been stopped.
        self.pictures.loaded.retain(|_, loaded| !matches!(loaded.found, Found::Coming));

        // One screen more on each side, so a small scroll back finds them again.
        let (count, screen) = (self.rows.visible.len(), rows.len());
        let near = rows.start.saturating_sub(screen).min(count)..(rows.end + screen).min(count);
        let near_keys: HashSet<u64> =
            self.rows.visible[near.clone()].iter().map(|&item| picture_key(&self.rows, item)).collect();
        let far = self.pictures.loaded.extract_if(|key, _| !near_keys.contains(key));
        let far: Vec<_> = far.filter_map(|(_, loaded)| loaded.found.image()).collect();
        free(far.into_iter(), Some(window), cx);
        let far = self.pictures.others.keep_only(&near_keys);
        free(far.into_iter(), Some(window), cx);
        self.ask_others(rows.start.min(count)..near.end, edge, window, cx);

        let near_items = self.rows.visible[near.clone()].to_vec();
        self.ask_clouds(&near_items, cx);
        let (mut thumbnails, mut icons, mut shared) = (Vec::new(), Vec::new(), Vec::new());
        let mut folders = Vec::new();
        // What is on screen comes first, then what comes next when scrolling on.
        for row in rows.start.min(count)..near.end {
            let item = self.rows.visible[row];
            let Some(path) = self.path(item) else { continue };
            let key = picture_key(&self.rows, item);
            let item = &self.rows.items[item];
            if let Some(ending) = shared_ending(item) {
                let known = cx.default_global::<SharedIcons>().0.contains_key(&(ending.clone(), edge));
                if !known && !shared.iter().any(|(_, other)| *other == ending) {
                    shared.push((path, ending));
                }
                continue;
            }
            let is_loaded = self.pictures.loaded.get(&key).is_some_and(|loaded| {
                loaded.edge == edge && loaded.size == item.size && loaded.modified == item.modified
            });
            // Reading a file that is only in the cloud would download it.
            if is_loaded || item.cloud_only {
                continue;
            }
            let kind = Kind::of(item);
            let wanted = Loaded { found: Found::Coming, size: item.size, modified: item.modified, edge };
            if matches!(kind, Kind::Other | Kind::App) {
                icons.push((path, key, wanted));
            } else if kind == Kind::Folder {
                folders.push((path, key, wanted));
            } else if self.chosen.thumbnails && kind.is_picture() && self.rows.archive.is_none() {
                // In an archive each one would have to be unpacked first.
                thumbnails.push((path, key, wanted));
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
        if !folders.is_empty() {
            let wanted = folders.iter().enumerate().map(|(id, (path, ..))| (id, path.clone()));
            asked.push((media.folder_icons(wanted.collect(), edge), folders));
        }
        let mut asked_any = false;
        for (running, items) in asked {
            // Without a worker the drawn icons stay, which is what a missing picture shows too.
            if let Ok(running) = running {
                let items: Vec<_> = items.into_iter().map(|(_, key, loaded)| (key, loaded)).collect();
                for (key, loaded) in &items {
                    // An older picture stays until the new one is here.
                    self.pictures.loaded.entry(*key).or_insert_with(|| loaded.clone());
                }
                asked_any = true;
                let reader = self.read_pictures(running, items, window, cx);
                self.pictures.readers.push(reader);
            }
        }
        if asked_any {
            cx.notify();
        }
        self.load_shared(shared, edge, cx);
    }

    /// Asks once for each ending. The pane may go, but the icons are for all of them.
    fn load_shared(&self, wanted: Vec<(ItemPath, String)>, edge: u32, cx: &mut Context<Self>) {
        if wanted.is_empty() {
            return;
        }
        let (paths, endings): (Vec<_>, Vec<_>) = wanted.into_iter().unzip();
        let Ok(running) = Backend::engine(cx).media.icons(paths.into_iter().enumerate().collect(), edge) else {
            return;
        };
        let icons = &mut cx.default_global::<SharedIcons>().0;
        icons.extend(endings.iter().map(|ending| ((ending.clone(), edge), Found::Nothing)));
        cx.spawn(async move |this, cx| {
            while let Some((id, picture)) = running.next().await {
                let (Some(ending), Some(image)) = (endings.get(id), to_image(picture)) else { continue };
                let key = (ending.clone(), edge);
                cx.update(|cx| cx.default_global::<SharedIcons>().0.insert(key, Found::Picture(image)));
                // The pane may be closed by now.
                let _ = this.update(cx, |_, cx| cx.notify());
            }
        })
        .detach();
    }

    fn read_pictures(
        &self,
        running: Running<(usize, Picture)>,
        items: Vec<(u64, Loaded)>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            let mut items: Vec<Option<(u64, Loaded)>> = items.into_iter().map(Some).collect();
            while let Some((id, picture)) = running.next().await {
                let Some((key, loaded)) = items.get_mut(id).and_then(Option::take) else { continue };
                let loaded = Loaded { found: to_image(picture).map_or(Found::Nothing, Found::Picture), ..loaded };
                if this.update_in(cx, |this, window, cx| this.keep_picture(key, loaded, window, cx)).is_err() {
                    return;
                }
            }
            // The rest has no picture. The pane may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                for (key, loaded) in items.into_iter().flatten() {
                    let loaded = Loaded { found: Found::Nothing, ..loaded };
                    this.keep_picture(key, loaded, window, cx);
                }
            });
        })
    }

    fn keep_picture(&mut self, key: u64, loaded: Loaded, window: &mut Window, cx: &mut Context<Self>) {
        let old = self.pictures.loaded.insert(key, loaded);
        free(old.and_then(|old| old.found.image()).into_iter(), Some(window), cx);
        cx.notify();
    }
}

/// Stands for the file. Names may repeat in the Recycle Bin and in the folders below, but not with their place.
pub fn picture_key(rows: &Rows, item: usize) -> u64 {
    let mut key = DefaultHasher::new();
    match rows.bin.get(item) {
        Some(place) => place.path.hash(&mut key),
        None => return key_in(rows.below.folder(item), &rows.items[item].name),
    }
    key.finish()
}

/// The same for a file by its name and the folder it is in, from the open folder.
pub fn key_in(folder: &Path, name: &str) -> u64 {
    let mut key = DefaultHasher::new();
    (folder, name).hash(&mut key);
    key.finish()
}

/// The ending, for a file whose icon is that of its ending.
fn shared_ending(item: &Item) -> Option<String> {
    if Kind::of(item) != Kind::Other {
        return None;
    }
    let ending = item.ending().to_ascii_lowercase();
    (!OWN_ICON.contains(&ending.as_str())).then_some(ending)
}

#[cfg(test)]
#[path = "../../../tests/unit/files/draw/pictures.rs"]
mod tests;
