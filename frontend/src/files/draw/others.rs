//! What other programs have for the files on screen: icons, small pictures and badges.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
    time::SystemTime,
};

use backend_core::{
    items::{Item, ItemKind},
    navigation::Place,
};
use backend_engine::{
    Running,
    media::{Badge, Look, LookWanted, is_picture},
};
use gpui::{
    AnyElement, App, Context, IntoElement, ObjectFit, ParentElement, RenderImage, Styled, StyledImage, Task, Window,
    div, img, px,
};

use super::pictures::{Found, free, picture_name};
use crate::files::{FolderView, words::Kind};
use crate::{
    app::Backend,
    preview::to_image,
    ui::{icons::icon, theme::colors},
};

/// Files that only lead to something else.
const LINKS: [&str; 2] = ["lnk", "url"];

#[derive(Default)]
pub struct Others {
    /// By `picture_name`.
    known: HashMap<String, Known>,
    /// Dropping it stops asking about what scrolled away.
    reader: Option<Task<()>>,
}

/// About one file.
#[derive(Default)]
struct Known {
    /// Nothing more comes.
    is_complete: bool,
    size: u64,
    modified: Option<SystemTime>,
    edge: u32,
    icon: Option<Arc<RenderImage>>,
    inside: Option<Arc<RenderImage>>,
    signs: Vec<Sign>,
}

enum Sign {
    /// One of ours, by its icon. It has a shape, so nobody needs to see its colour.
    Ours(&'static str),
    Theirs(Arc<RenderImage>),
}

impl Known {
    fn into_images(self) -> impl Iterator<Item = Arc<RenderImage>> {
        let signs = self.signs.into_iter().filter_map(|sign| match sign {
            Sign::Ours(_) => None,
            Sign::Theirs(image) => Some(image),
        });
        self.icon.into_iter().chain(self.inside).chain(signs)
    }

    fn is_empty(&self) -> bool {
        self.icon.is_none() && self.inside.is_none() && self.signs.is_empty()
    }

    fn add(&mut self, look: Look) {
        match look {
            Look::Icon(picture) => self.icon = to_image(picture),
            Look::Inside(picture) => self.inside = to_image(picture),
            Look::Badges(badges) => self.signs = badges.into_iter().filter_map(sign).collect(),
        }
    }
}

fn sign(badge: Badge) -> Option<Sign> {
    match badge {
        Badge::Link => Some(Sign::Ours("link")),
        Badge::Shared => Some(Sign::Ours("share")),
        Badge::Other(picture) => to_image(picture).map(Sign::Theirs),
    }
}

impl Others {
    /// Their picture for this file, if there is one.
    pub fn found(&self, name: &str) -> Option<Found> {
        let known = self.known.get(name)?;
        known.inside.clone().map(Found::Inside).or_else(|| known.icon.clone().map(Found::Picture))
    }

    /// Forgets all others, and those that were asked about without an answer yet. Gives the images to free.
    pub fn keep_only(&mut self, names: &HashSet<&str>) -> Vec<Arc<RenderImage>> {
        self.reader = None;
        let is_old = |name: &String, known: &mut Known| {
            !names.contains(name.as_str()) || (!known.is_complete && known.is_empty())
        };
        let old: Vec<_> = self.known.extract_if(is_old).collect();
        old.into_iter().flat_map(|(_, known)| known.into_images()).collect()
    }

    pub fn into_images(self) -> impl Iterator<Item = Arc<RenderImage>> {
        self.known.into_values().flat_map(Known::into_images)
    }
}

impl FolderView {
    /// Asks other programs about these rows. Without the plugin nothing comes, and our own icons stay.
    pub(super) fn ask_others(&mut self, rows: Range<usize>, edge: u32, window: &mut Window, cx: &mut Context<Self>) {
        // Other programs cannot look into an archive.
        if !matches!(self.place, Place::Folder(_)) || self.rows.archive.is_some() {
            return;
        }
        let (mut wanted, mut names, mut old) = (Vec::new(), Vec::new(), Vec::new());
        for row in rows {
            let position = self.rows.visible[row];
            let (Some(path), item) = (self.path(position), &self.rows.items[position]) else { continue };
            let name = picture_name(&self.rows, position);
            let is_known = self
                .pictures
                .others
                .known
                .get(name)
                .is_some_and(|known| (known.size, known.modified, known.edge) == (item.size, item.modified, edge));
            // Reading a file that is only in the cloud would download it.
            if is_known || item.cloud_only {
                continue;
            }
            let (id, kind) = (wanted.len(), Kind::of(item));
            // In rows there is no room to read a page, so there the icon of its kind says more.
            let shows_inside = self.chosen.thumbnails && (self.icons.is_some() || kind.is_picture());
            wanted.push(LookWanted {
                id,
                size: item.size,
                modified: item.modified,
                icon: matches!(kind, Kind::App | Kind::Other),
                inside: item.kind == ItemKind::File && shows_inside && !is_picture(&path),
                path,
            });
            names.push(name.to_owned());
            let new = Known { size: item.size, modified: item.modified, edge, ..Known::default() };
            old.extend(self.pictures.others.known.insert(name.to_owned(), new));
        }
        free(old.into_iter().flat_map(Known::into_images), Some(window), cx);
        if wanted.is_empty() {
            return;
        }
        // Without a thread our own icons stay.
        if let Ok(running) = Backend::engine(cx).media.looks(wanted, edge) {
            self.pictures.others.reader = Some(Self::read_others(running, names, cx));
        }
    }

    pub(super) fn read_others(running: Running<(usize, Look)>, names: Vec<String>, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            while let Some((id, look)) = running.next().await {
                let kept = this.update(cx, |this, cx| {
                    let known = names.get(id).and_then(|name| this.pictures.others.known.get_mut(name));
                    if let Some(known) = known {
                        known.add(look);
                        cx.notify();
                    }
                });
                if kept.is_err() {
                    return;
                }
            }
            // The pane may be closed by now.
            let _ = this.update(cx, |this, _| {
                for name in names {
                    if let Some(known) = this.pictures.others.known.get_mut(&name) {
                        known.is_complete = true;
                    }
                }
            });
        })
    }

    /// The signs in the lower left corner of an icon. `small` is the size of ours, and `whole` that of the icon.
    pub(super) fn badges(&self, position: usize, small: f32, whole: f32, cx: &App) -> Option<AnyElement> {
        let known = self.pictures.others.known.get(picture_name(&self.rows, position));
        let signs = known.map(|known| &known.signs[..]).unwrap_or_default();
        let mut ours: Vec<_> =
            signs.iter().filter_map(|sign| if let Sign::Ours(name) = sign { Some(*name) } else { None }).collect();
        if is_link(&self.rows.items[position]) && !ours.contains(&"link") {
            ours.push("link");
        }
        let theirs = signs.iter().filter_map(|sign| if let Sign::Theirs(image) = sign { Some(image) } else { None });
        let theirs: Vec<_> = theirs
            .map(|image| {
                img(image.clone()).absolute().left_0().bottom_0().size(px(whole)).object_fit(ObjectFit::Contain)
            })
            .collect();
        if ours.is_empty() && theirs.is_empty() {
            return None;
        }
        let colors = colors(cx);
        let ours = ours.into_iter().map(|name| {
            let disc = div().size(px(small)).rounded_full().bg(colors.page).flex().items_center().justify_center();
            disc.child(icon(name, px(small * 0.75)).text_color(colors.text))
        });
        let place = div().absolute().left_0().bottom_0().size(px(whole)).children(theirs);
        Some(place.child(div().absolute().left_0().bottom_0().flex().children(ours)).into_any_element())
    }
}

fn is_link(item: &Item) -> bool {
    item.kind == ItemKind::File && LINKS.iter().any(|ending| ending.eq_ignore_ascii_case(item.ending()))
}

#[cfg(test)]
#[path = "../../../tests/unit/files/draw/others.rs"]
mod tests;
