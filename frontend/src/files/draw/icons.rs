//! What an item looks like: the icon of its kind, its Windows icon, or a picture of what is inside.

use std::{path::Path, sync::Arc};

use gpui::{
    AnyElement, App, Context, Img, IntoElement, ObjectFit, ParentElement, RenderImage, Rgba, Styled, StyledImage,
    Window, div, img, px,
};

use crate::files::{
    FolderView,
    draw::items::Frame,
    draw::pictures::Found,
    sizes::{ROW_ICON, Tile},
    words::{Kind, KindLook},
};
use crate::ui::{
    controls::quiet,
    icons::{self, icon},
    motion,
    theme::{Colors, colors},
};

impl FolderView {
    pub(in crate::files) fn row_picture(
        &self,
        position: usize,
        size: f32,
        frame: &Frame,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        // Parts of an icon that is 30 wide.
        let part = |of: f32| px(size * of / ROW_ICON);
        let item = &self.rows.items[position];
        let kind = Kind::of(item);
        let found = self.found(position, window, cx);
        let is_video = kind == Kind::Video && matches!(found, Found::Picture(_) | Found::Inside(_));
        let picture = match found {
            Found::Picture(image) | Found::Inside(image) if kind.is_picture() => {
                let image = cut(image, size, size * 23. / ROW_ICON).rounded(px(3.));
                image.into_any_element()
            }
            Found::Picture(image) => img(image).size(px(size)).object_fit(ObjectFit::ScaleDown).into_any_element(),
            _ => kind_icon(kind, size, cx),
        };
        let play = is_video.then(|| {
            let disc =
                div().absolute().left(part(9.)).top(part(9.)).size(part(12.)).rounded_full().bg(ink(&frame.colors));
            disc.child(icon("play-mark", part(12.)).text_color(frame.colors.page))
        });
        let cloud = self.cloud_sign(position, 11., frame);
        div()
            .relative()
            .flex_none()
            .size(px(size))
            .flex()
            .items_center()
            .child(picture)
            .children(play)
            .children(cloud)
            .children(self.badges(position, 12., ROW_ICON, cx))
            .into_any_element()
    }

    pub(in crate::files) fn tile_picture(
        &self,
        position: usize,
        tile: &Tile,
        frame: &Frame,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let item = &self.rows.items[position];
        let kind = Kind::of(item);
        let (width, height) = tile.thumbnail;
        let shows_inside = kind.is_picture() && self.chosen.thumbnails && !item.cloud_only;
        let badges = self.badges(position, 24., tile.icon, cx);
        match self.found(position, window, cx) {
            Found::Inside(image) if !kind.is_picture() => {
                // All of a page can be seen.
                let image =
                    img(image).max_w(px(width)).max_h(px(height)).rounded(px(4.)).object_fit(ObjectFit::Contain);
                div().relative().child(image).children(badges).into_any_element()
            }
            Found::Picture(image) | Found::Inside(image) if kind.is_picture() => {
                let image = cut(image, width, height).rounded(px(8.));
                let play = (kind == Kind::Video).then(|| {
                    div()
                        .absolute()
                        .left(px((width - 34.) / 2.))
                        .top(px((height - 34.) / 2.))
                        .size(px(34.))
                        .rounded_full()
                        .bg(ink(&frame.colors))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("play", px(22.)).text_color(frame.colors.page))
                });
                div().relative().child(image).children(play).children(badges).into_any_element()
            }
            Found::Picture(image) => {
                let icon = img(image).size(px(tile.icon)).object_fit(ObjectFit::ScaleDown);
                div().relative().child(icon).children(badges).into_any_element()
            }
            found @ (Found::NotAsked | Found::Coming) if shows_inside => {
                let place = div()
                    .w(px(width))
                    .h(px(height))
                    .rounded(px(8.))
                    .bg(quiet(cx))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("image", px(26.)).text_color(frame.colors.muted));
                if matches!(found, Found::Coming) {
                    motion::waiting(place, ("coming", position)).into_any_element()
                } else {
                    place.into_any_element()
                }
            }
            _ => {
                let cloud = self.cloud_sign(position, 24., frame);
                div()
                    .relative()
                    .child(kind_icon(kind, tile.icon, cx))
                    .children(cloud)
                    .children(badges)
                    .into_any_element()
            }
        }
    }
}

/// The middle of a picture, in exactly this place. Without a shape it would take its own, and lie over what is below.
pub(in crate::files) fn cut(image: Arc<RenderImage>, width: f32, height: f32) -> Img {
    img(image).flex_none().w(px(width)).h(px(height)).aspect_ratio(width / height).object_fit(ObjectFit::Cover)
}

/// Our own icon for the file at `path`, by its ending. Every screen shows the same one.
pub fn file_icon(path: &Path, size: f32, cx: &App) -> AnyElement {
    let ending = path.extension().unwrap_or_default().to_string_lossy();
    kind_icon(Kind::of_ending(&ending), size, cx)
}

/// Our own icon for this kind of item.
pub fn kind_icon(kind: Kind, size: f32, cx: &App) -> AnyElement {
    match kind {
        Kind::Folder => icons::folder(px(size), cx).into_any_element(),
        Kind::Archive => icons::archive(px(size), cx).into_any_element(),
        _ => icons::file_with(kind.letters(), kind.color(&colors(cx)), px(size), cx).into_any_element(),
    }
}

/// Behind the white sign on a video, dark in both themes.
fn ink(colors: &Colors) -> Rgba {
    if colors.dark { colors.on_accent } else { colors.text }
}

#[cfg(test)]
#[path = "../../../tests/unit/files/draw/icons.rs"]
mod tests;
