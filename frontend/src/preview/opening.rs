//! Takes what the engine sends of a file, and shows it.

use std::{io, sync::Arc};

use backend_engine::{Running, media};
use gpui::{Context, Entity, Task, Window, prelude::*};
use gpui_component::WindowExt;

use super::{
    Preview, Shown, VERY_SLOW,
    content::Content,
    panel::{self, Kind},
    password::{PasswordEvent, PasswordView},
    picture::{self, PictureView},
    pixels,
};
use crate::app::Backend;

impl Preview {
    /// Shows what the engine sends.
    pub(super) fn fill_from(
        opening: io::Result<Running<media::Preview>>,
        edge: u32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            // Windows had no thread to spare.
            let Ok(opening) = opening else {
                let _ = this.update(cx, |this, cx| this.fail("no_thread", cx));
                return;
            };
            while let Some(preview) = opening.next().await {
                let drawing = match preview {
                    media::Preview::Drawing(bytes) => Arc::<[u8]>::from(bytes),
                    preview => {
                        // An error means that the preview has closed.
                        let _ = this.update_in(cx, |this, window, cx| this.fill(preview, edge, window, cx));
                        continue;
                    }
                };
                let Ok(drawn) = this.update(cx, |_, cx| pixels::draw(drawing.clone(), edge, cx)) else {
                    return;
                };
                let drawn = drawn.await;
                let _ = this.update_in(cx, |this, window, cx| match drawn {
                    Some(image) => {
                        let view = this.picture(edge, window, cx);
                        view.update(cx, |view, cx| view.set_drawing(drawing, image, cx));
                        this.arrived();
                    }
                    None => this.fail("damaged", cx),
                });
            }
        })
    }

    pub(super) fn fill(&mut self, preview: media::Preview, edge: u32, window: &mut Window, cx: &mut Context<Self>) {
        match preview {
            media::Preview::Small(picture) => {
                self.picture(edge, window, cx).update(cx, |view, cx| view.set_small(picture, cx));
            }
            media::Preview::Sharp(picture) => {
                self.picture(edge, window, cx).update(cx, |view, cx| view.set_sharp(picture, cx));
                self.arrived();
            }
            media::Preview::Progress { done, total } => {
                if let Some(shown) = self.shown.as_mut().filter(|shown| shown.started.elapsed() >= VERY_SLOW) {
                    shown.progress = Some((done, total));
                    cx.notify();
                }
            }
            media::Preview::Problem(code) => self.fail(code, cx),
            media::Preview::Password { is_wrong } => self.ask_password(is_wrong, window, cx),
            file => {
                let Some(path) = self.shown.as_ref().map(|shown| shown.path.clone()) else { return };
                if let Some(content) = self.view(file, &path, window, cx) {
                    // The keyboard was in the box for the password.
                    if !self.focus.contains_focused(window, cx) || window.has_focused_input(cx) {
                        window.focus(&self.focus, cx);
                    }
                    self.set(content, cx);
                    self.arrived();
                }
            }
        }
    }

    fn ask_password(&mut self, is_wrong: bool, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| PasswordView::new(is_wrong, window, cx));
        cx.subscribe_in(&view, window, |this, _, event: &PasswordEvent, window, cx| match event {
            PasswordEvent::Close => this.hide(cx),
            PasswordEvent::Try(password) => {
                let Some(shown) = &mut this.shown else { return };
                let edge = picture::edge(panel::body(Kind::Wide, window).size, window);
                let opening = Backend::engine(cx).media.unlock(shown.path.clone(), password.clone());
                shown.opening = Self::fill_from(opening, edge, window, cx);
            }
        })
        .detach();
        self.set(Content::Password(view), cx);
        self.arrived();
    }

    /// The picture on screen, or a new one.
    pub(super) fn picture(&mut self, edge: u32, window: &mut Window, cx: &mut Context<Self>) -> Entity<PictureView> {
        if let Some(Shown { content: Content::Picture(view), .. }) = &self.shown {
            return view.clone();
        }
        let path = self.shown.as_ref().map(|shown| shown.path.clone()).unwrap_or_default();
        let view = cx.new(|cx| PictureView::new(path, edge, self.run.clone(), window, cx));
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        self.set(Content::Picture(view.clone()), cx);
        view
    }

    /// Nothing more is loading, so nothing may draw again by itself.
    pub(super) fn arrived(&mut self) {
        if let Some(shown) = &mut self.shown {
            (shown.is_loading, shown.progress) = (false, None);
        }
    }
}
