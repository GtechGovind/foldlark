//! What an item looks like inside, for a card: its picture, its first lines, or its icon.

use std::{sync::Arc, time::Duration};

use backend_core::items::{ItemKind, ItemPath};
use backend_engine::media::Glance;
use gpui::{
    Context, IntoElement, ObjectFit, Render, RenderImage, SharedString, Task, Window, div, img, prelude::*, px,
};

use super::{draw, to_image};
use crate::{
    app::Backend,
    home::words::color,
    ui::{
        icons,
        motion::waiting,
        theme::{MONO, colors},
    },
};

/// What comes sooner than this replaces nothing, so nothing flashes.
const SLOW: Duration = Duration::from_millis(100);
/// Longest side in pixels, sharp enough for a card at twice the usual size.
const EDGE: u32 = 512;
const COLUMNS: usize = 60;
const ROWS: usize = 12;
const ICON: f32 = 64.;

/// Fills the box it is put into. It draws itself again only when it has something new.
pub struct Cover {
    corners: f32,
    of: Option<(ItemPath, ItemKind, Version)>,
    inside: Inside,
    /// Dropping it stops the reading.
    _reader: Task<()>,
}

/// Changes when the item may look different.
type Version = Option<std::time::SystemTime>;

enum Inside {
    /// Nothing is drawn yet.
    Reading,
    /// It takes a while, so something soft shows that it goes on.
    Slow,
    /// `true` when nothing of it may be cut off.
    Picture(Arc<RenderImage>, bool),
    Text(Vec<SharedString>),
    Icon,
}

impl Cover {
    /// `corners` is how round the box is. GPUI cuts nothing off at round corners.
    pub fn new(corners: f32, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            if let Inside::Picture(picture, _) = std::mem::replace(&mut this.inside, Inside::Icon) {
                cx.drop_image(picture, None);
            }
        })
        .detach();
        Self { corners, of: None, inside: Inside::Reading, _reader: Task::ready(()) }
    }

    /// Looks into the item. The same item in the same version is not read again.
    pub fn show(&mut self, path: &ItemPath, kind: ItemKind, version: Version, cx: &mut Context<Self>) {
        if self.of.as_ref().is_some_and(|of| of.0 == *path && of.2 == version) {
            return;
        }
        // The old look of the same item stays until the new one is here.
        if self.of.as_ref().is_none_or(|of| of.0 != *path) {
            self.put(Inside::Reading, cx);
        }
        self.of = Some((path.clone(), kind, version));
        let reading = Backend::engine(cx).media.glance(path.clone(), EDGE, COLUMNS, ROWS);
        self._reader = cx.spawn(async move |this, cx| {
            let slow = cx.background_executor().timer(SLOW);
            let slow = cx.spawn({
                let this = this.clone();
                async move |cx| {
                    slow.await;
                    // The card may be gone by now.
                    let _ = this.update(cx, |this, cx| {
                        if matches!(this.inside, Inside::Reading) {
                            this.put(Inside::Slow, cx);
                        }
                    });
                }
            });
            let found = match reading {
                Ok(reading) => reading.next().await,
                // Windows has no thread to spare. The icon stays.
                Err(_) => None,
            };
            drop(slow);
            let inside = match found {
                Some(Glance::Picture(picture)) => {
                    to_image(picture).map_or(Inside::Icon, |picture| Inside::Picture(picture, false))
                }
                Some(Glance::Drawing(bytes)) => {
                    // The card may be gone by now.
                    let Ok(drawn) = this.update(cx, |_, cx| draw(bytes.into(), EDGE, cx)) else { return };
                    drawn.await.map_or(Inside::Icon, |picture| Inside::Picture(picture, true))
                }
                Some(Glance::Text(rows)) => {
                    Inside::Text(rows.into_iter().map(|row| SharedString::from(row.to_string())).collect())
                }
                None => Inside::Icon,
            };
            // The card may be gone by now.
            let _ = this.update(cx, |this, cx| this.put(inside, cx));
        });
    }

    /// Gives the memory of the picture before on the graphics card back.
    fn put(&mut self, inside: Inside, cx: &mut Context<Self>) {
        if let Inside::Picture(old, _) = std::mem::replace(&mut self.inside, inside) {
            cx.drop_image(old, None);
        }
        cx.notify();
    }
}

impl Render for Cover {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let full = div().relative().size_full().overflow_hidden().rounded(px(self.corners));
        match &self.inside {
            Inside::Reading => full.into_any_element(),
            Inside::Slow => full
                .child(waiting(div().size_full().rounded(px(self.corners)).bg(colors.line), "cover"))
                .into_any_element(),
            Inside::Picture(picture, is_whole) => full
                // What is see-through lies on paper too.
                .bg(colors.page)
                .child(
                    img(picture.clone())
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded(px(self.corners))
                        .object_fit(if *is_whole { ObjectFit::Contain } else { ObjectFit::Cover }),
                )
                .into_any_element(),
            // On paper, as the picture of a page would be.
            Inside::Text(rows) => full
                .p(px(18.))
                .bg(colors.page)
                .text_color(colors.page_edge)
                .font_family(MONO)
                .text_size(px(11.))
                .line_height(px(16.))
                // Cut off at the margin of the paper and not at its edge.
                .child(
                    div()
                        .size_full()
                        .overflow_hidden()
                        .children(rows.iter().map(|row| div().h(px(16.)).whitespace_nowrap().child(row.clone()))),
                )
                .into_any_element(),
            Inside::Icon => {
                let icon = match &self.of {
                    Some((path, ItemKind::File, _)) => {
                        icons::file(color(path, &colors), px(ICON), cx).into_any_element()
                    }
                    _ => icons::folder(px(ICON), cx).into_any_element(),
                };
                full.flex().items_center().justify_center().child(icon).into_any_element()
            }
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/cover.rs"]
mod tests;
