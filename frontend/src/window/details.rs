//! What the panel beside the files shows: a first look inside the selected file, and facts about it.

use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use backend_core::{
    items::{Item, ItemPath},
    logs::{Job, events::PREVIEW_OPEN},
    navigation::{Place, is_remote},
    settings::ViewAs,
};
use backend_engine::{
    drives::{Permissions, linux_path},
    media::{Media, Picture, PictureFacts, Preview, Row, Wanted},
};
use gpui::{Context, RenderImage, SharedString, Task, Window};

use super::{MainWindow, links::target_of};
use crate::{
    app::Backend,
    files::{FolderFacts, words::Kind},
    preview::{draw, to_image},
};

/// In a smaller window the files need the room.
const WINDOW: f32 = 1000.;
/// Letters in a row of text, and the rows that fit.
const COLUMNS: usize = 32;
const ROWS: usize = 14;
/// Sharp enough for this panel at twice the usual size.
const EDGE: u32 = 512;
/// What takes longer gets a placeholder.
const SLOW: Duration = Duration::from_millis(100);

/// While the selection moves on faster than this, nothing is read. The last file is read when it rests.
const REST: Duration = Duration::from_millis(120);

/// A larger file on a server is not loaded only because it was selected.
const FROM_SERVER: u64 = 2 << 20;

/// What to show of a file.
#[derive(Default)]
pub(super) enum Inside {
    #[default]
    Reading,
    /// Nothing to see, so its icon stands for it.
    Closed,
    Image(Arc<RenderImage>),
    /// The first rows, and the title of a written page.
    Text(Option<SharedString>, SharedString),
}

/// The first look at the selected file.
#[derive(Default)]
pub struct Details {
    pub(super) of: Option<(ItemPath, Option<SystemTime>)>,
    pub(super) inside: Inside,
    pub(super) picture: Option<PictureFacts>,
    /// Who may do what, for what is on a server or in a Linux system.
    pub(super) rights: Option<Permissions>,
    /// Where a link leads.
    pub(super) target: Option<ItemPath>,
    following: Option<Task<()>>,
    pub(super) is_slow: bool,
    /// When this file was selected.
    since: Option<Instant>,
    /// Dropping them stops the loading.
    jobs: Vec<Task<()>>,
}

impl MainWindow {
    /// Two folders side by side and the Recycle Bin need all the room.
    pub(super) fn details_fit(&self, window: &Window, cx: &Context<Self>) -> bool {
        f32::from(window.viewport_size().width) >= WINDOW
            && self.active_panes().is_some_and(|panes| {
                !panes.is_split()
                    && matches!(panes.active().current().place, Place::Folder(_) | Place::Photos | Place::List(_))
            })
            && (self.is_in_columns(cx) || Backend::engine(cx).settings.read(|settings| settings.show_details))
    }

    /// Columns always end with a preview.
    fn is_in_columns(&self, cx: &Context<Self>) -> bool {
        let folder = self.active_pane().and_then(|pane| pane.shown_folder());
        folder.is_some_and(|folder| folder.read(cx).view(cx).view_as == ViewAs::Columns)
    }

    /// Looks into the file when another one is selected.
    pub(super) fn details_follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.active_pane().filter(|_| self.details_fit(window, cx)).and_then(|pane| pane.shown_folder());
        let folder = folder.cloned();
        self.sum_follow(folder.as_ref(), cx);
        let is_loading = folder.as_ref().is_some_and(|folder| is_empty_yet(folder.read(cx).facts()));
        let selected = folder.as_ref().and_then(|folder| folder.read(cx).only_selected());
        let is_packed = folder.is_some_and(|folder| folder.read(cx).archive().is_some());
        let of = match (&selected, self.active_panes().map(|panes| &panes.active().current().place)) {
            (Some((path, item)), _) => Some((path.clone(), item.modified)),
            // The folder itself, so that its placeholder comes in time.
            (None, Some(Place::Folder(folder))) if is_loading => Some((folder.clone(), None)),
            _ => None,
        };
        if of == self.details.of {
            return;
        }
        let (old, now) = (std::mem::take(&mut self.details), cx.background_executor().now());
        let is_moving = old.since.is_some_and(|since| now.duration_since(since) < REST);
        self.details.since = Some(now);
        if let Inside::Image(old) = old.inside {
            cx.drop_image(old, Some(window));
        }
        let has_job = of.is_some();
        self.details.of = of;
        if let Some((path, _)) = &selected {
            self.read_rights(path, cx);
        }
        // Looking into a shortcut that is only in the cloud would download it, and others are not on the disk.
        if let Some((path, _)) =
            selected.as_ref().filter(|(path, item)| !item.cloud_only && !is_packed && !is_remote(path))
        {
            self.read_target(path.clone(), cx);
        }
        match selected {
            // Reading a file that is only in the cloud would download it.
            // One in an archive would have to be unpacked for it, and an archive only has a list.
            Some((_, item))
                if item.cloud_only || is_packed || matches!(Kind::of(&item), Kind::Folder | Kind::Archive) =>
            {
                self.details.inside = Inside::Closed;
            }
            // All of it would have to come from the server, only for a first look.
            Some((path, item)) if is_remote(&path) && item.size > FROM_SERVER => self.details.inside = Inside::Closed,
            Some((path, item)) if is_moving => self.details.jobs.push(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(REST).await;
                let _ = this.update(cx, |this, cx| this.read_details(path, &item, cx));
            })),
            Some((path, item)) => self.read_details(path, &item, cx),
            None => {}
        }
        if has_job && matches!(self.details.inside, Inside::Reading) {
            self.details.jobs.push(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SLOW).await;
                // The window may be closed by now.
                let _ = this.update(cx, |this, cx| {
                    this.details.is_slow = true;
                    cx.notify();
                });
            }));
        }
    }

    /// Files of Windows have none of these.
    fn read_rights(&mut self, path: &ItemPath, cx: &mut Context<Self>) {
        if !is_remote(path) && linux_path(path).is_none() {
            return;
        }
        // Without a thread the panel leaves them out.
        let Ok(rights) = Backend::engine(cx).drives.permissions(path.clone()) else { return };
        self.details.jobs.push(cx.spawn(async move |this, cx| {
            let rights = rights.next().await;
            let _ = this.update(cx, |this, cx| {
                this.details.rights = rights;
                cx.notify();
            });
        }));
    }

    fn read_target(&mut self, path: ItemPath, cx: &mut Context<Self>) {
        let engine = Backend::engine(cx).clone();
        self.details.following = Some(cx.spawn(async move |this, cx| {
            let Some(target) = target_of(&engine, path).await else { return };
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| {
                this.details.target = Some(target);
                cx.notify();
            });
        }));
    }

    fn read_details(&mut self, path: ItemPath, item: &Item, cx: &mut Context<Self>) {
        let job = Job::start(PREVIEW_OPEN);
        let (kind, media) = (Kind::of(item), Backend::engine(cx).media);
        if matches!(kind, Kind::Image | Kind::Other)
            // Without a thread the panel leaves these facts out.
            && let Ok(facts) = media.picture_facts(path.clone())
        {
            self.details.jobs.push(cx.spawn(async move |this, cx| {
                let facts = facts.next().await;
                let _ = this.update(cx, |this, cx| {
                    this.details.picture = facts;
                    cx.notify();
                });
            }));
        }
        let wanted = Wanted { id: 0, path, size: item.size, modified: item.modified };
        self.details.jobs.push(cx.spawn(async move |this, cx| {
            let inside = match look_inside(&media, wanted, kind).await {
                Some(Found::Text(rows)) => page(&rows, kind),
                Some(Found::Picture(picture)) => to_image(picture).map_or(Inside::Closed, Inside::Image),
                Some(Found::Drawing(svg)) => {
                    cx.update(|cx| draw(svg.into(), EDGE, cx)).await.map_or(Inside::Closed, Inside::Image)
                }
                None => Inside::Closed,
            };
            let _ = this.update(cx, |this, cx| {
                this.details.inside = inside;
                job.done(None);
                cx.notify();
            });
        }));
    }
}

/// The folder is still being read and has nothing to show.
pub(super) fn is_empty_yet(facts: FolderFacts) -> bool {
    facts.is_loading && facts.shown == 0
}

enum Found {
    Picture(Picture),
    /// An SVG file.
    Drawing(Vec<u8>),
    Text(Vec<Row>),
}

/// The small picture of Windows, or else the beginning of the file.
async fn look_inside(media: &Media, file: Wanted, kind: Kind) -> Option<Found> {
    let path = file.path.clone();
    if kind.has_thumbnail()
        && let Ok(pictures) = media.thumbnails(vec![file], EDGE)
        && let Some((_, picture)) = pictures.next().await
    {
        return Some(Found::Picture(picture));
    }
    match media.first_look(path, EDGE, COLUMNS).ok()?.next().await? {
        Preview::Small(picture) | Preview::Sharp(picture) => Some(Found::Picture(picture)),
        Preview::Drawing(svg) => Some(Found::Drawing(svg)),
        Preview::Text(_, rows) if !rows.rows.is_empty() => Some(Found::Text(rows.rows)),
        _ => None,
    }
}

/// The first rows of a text. A written page starts with its title when its first line is a short one.
fn page(rows: &[Row], kind: Kind) -> Inside {
    let start = rows.iter().position(|row| !row.text.trim().is_empty()).unwrap_or(rows.len());
    let mut rows = &rows[start..];
    let mut title = None;
    if matches!(kind, Kind::Document | Kind::Text)
        && let [first, rest @ ..] = rows
        && rest.first().is_none_or(|next| next.position != first.position)
    {
        title = Some(SharedString::from(first.text.trim_start_matches('#').trim().to_owned()));
        // The gap below the title is always the same.
        rows = &rest[rest.iter().position(|row| !row.text.trim().is_empty()).unwrap_or(rest.len())..];
    }
    let rows: Vec<&str> = rows.iter().take(ROWS).map(|row| &*row.text).collect();
    Inside::Text(title, rows.join("\n").into())
}

#[cfg(test)]
#[path = "../../tests/unit/window/details.rs"]
mod tests;
