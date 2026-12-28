//! Gets the pages around the visible ones from the engine, and forgets the others.

use std::{rc::Rc, sync::Arc};

use gpui::{Context, RenderImage, Window};

use super::{letters::Letters, pages::PagesView, pixels::to_image};
use crate::app::Backend;

/// The most points of one drawn page.
const MOST_POINTS: f64 = 12e6;

/// A drawn page. Without an image it could not be drawn.
pub struct Drawn {
    pub image: Option<Arc<RenderImage>>,
    /// The pixels that were asked for.
    pub width: u32,
}

impl PagesView {
    /// The pixels that a page needs now.
    pub(super) fn pixels(&self, page: usize, window: &Window) -> u32 {
        let (width, height) = self.paper.size(page, self.width());
        let most = (MOST_POINTS * width / height).sqrt();
        (width * f64::from(window.scale_factor())).min(most).ceil().max(1.) as u32
    }

    /// Asks for what is missing, and forgets what is far away.
    pub(super) fn fetch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let visible = self.visible();
        let near = visible.start.saturating_sub(1)..(visible.end + 1).min(self.paper.count());
        let far: Vec<usize> = self.drawn.keys().filter(|page| !near.contains(page)).copied().collect();
        for image in far.iter().filter_map(|page| self.drawn.remove(page)?.image) {
            cx.drop_image(image, Some(window));
        }
        let wanted = visible.clone().chain([visible.end, visible.start.wrapping_sub(1)]);
        let wanted: Vec<usize> = wanted.filter(|page| near.contains(page)).collect();
        if self.drawing.is_none() {
            let missing =
                |page: &&usize| self.drawn.get(page).is_none_or(|drawn| drawn.width != self.pixels(**page, window));
            if let Some(page) = wanted.iter().find(missing).copied() {
                self.draw_page(page, self.pixels(page, window), window, cx);
            }
        }
        if self.reading.is_none()
            && let Some(page) = wanted.iter().find(|page| !self.letters.contains_key(page)).copied()
        {
            self.read_letters(page, cx);
        }
    }

    fn draw_page(&mut self, page: usize, width: u32, window: &Window, cx: &mut Context<Self>) {
        let drawing = Backend::engine(cx).media.page(&self.pages, page, width);
        self.drawing = Some(cx.spawn_in(window, async move |this, cx| {
            let picture = match &drawing {
                Ok(drawing) => drawing.next().await.and_then(Result::ok),
                Err(_) => None,
            };
            // An error means that the preview has closed.
            let _ = this.update_in(cx, |this, window, cx| {
                this.drawing = None;
                let image = picture.and_then(to_image);
                let old = this.drawn.insert(page, Drawn { image, width });
                if let Some(old) = old.and_then(|old| old.image) {
                    cx.drop_image(old, Some(window));
                }
                cx.notify();
            });
        }));
    }

    fn read_letters(&mut self, page: usize, cx: &mut Context<Self>) {
        let reading = Backend::engine(cx).media.letters(&self.pages, page);
        self.reading = Some(cx.spawn(async move |this, cx| {
            let lines = match &reading {
                Ok(reading) => reading.next().await.unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            let _ = this.update(cx, |this, cx| {
                this.reading = None;
                this.letters.insert(page, Rc::new(Letters::new(lines)));
                cx.notify();
            });
        }));
    }
}
