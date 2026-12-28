//! Takes what the engine sends of a file, and shows it.

use std::{io, sync::Arc};

use backend_core::items::ItemPath;
use backend_engine::{Running, media};
use gpui::{AsyncWindowContext, Context, Entity, Task, WeakEntity, Window, prelude::*};
use gpui_component::WindowExt;

use super::{
    Preview, Shown, VERY_SLOW,
    archive::{ArchiveView, Listing},
    content::Content,
    panel::{self, Kind},
    password::{PasswordEvent, PasswordView},
    picture::{self, PictureView},
    pixels,
};
use crate::app::Backend;

impl Preview {
    /// Shows what the engine sends of `path`.
    pub(super) fn fill_from(
        opening: io::Result<Running<media::Preview>>,
        path: ItemPath,
        edge: u32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let media = Backend::engine(cx).media;
        let page = panel::body(Kind::Picture, window).size.map(|side| (f32::from(side) * window.scale_factor()) as u32);
        cx.spawn_in(window, async move |this, cx| {
            // Windows had no thread to spare.
            let Ok(opening) = opening else {
                let _ = this.update(cx, |this, cx| this.fail("no_thread", cx));
                return;
            };
            while let Some(preview) = opening.next().await {
                let drawing = match preview {
                    media::Preview::Archive(contents) => {
                        let listing = cx.background_spawn(async move { Listing::of(&contents) }).await;
                        // An error means that the preview has closed.
                        let _ = this.update(cx, |this, cx| {
                            this.set(Content::Archive(cx.new(|_| ArchiveView::new(listing))), cx);
                            this.arrived();
                        });
                        continue;
                    }
                    media::Preview::Drawing(bytes) => Arc::<[u8]>::from(bytes),
                    // Perhaps another program can draw it.
                    media::Preview::Problem("no_preview") => {
                        let page = media.page_by_others(path.clone(), page.width, page.height);
                        Self::follow_page(this.clone(), page, edge, cx).await;
                        continue;
                    }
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

    /// Shows what another program draws, each time more of it is there.
    async fn follow_page(
        this: WeakEntity<Self>,
        page: io::Result<Running<Result<media::Picture, &'static str>>>,
        edge: u32,
        cx: &mut AsyncWindowContext,
    ) {
        let mut code = Some("no_preview");
        if let Ok(page) = page {
            while let Some(drawn) = page.next().await {
                code = drawn.as_ref().err().copied();
                let Ok(picture) = drawn else { break };
                // An error means that the preview has closed.
                let _ = this.update_in(cx, |this, window, cx| {
                    this.picture(edge, window, cx).update(cx, |view, cx| view.set_page(picture, cx));
                    this.arrived();
                });
            }
        }
        if let Some(code) = code {
            let _ = this.update(cx, |this, cx| this.fail(code, cx));
        }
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
            media::Preview::Folder => self.folder_look(window, cx),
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
                shown.opening = Self::fill_from(opening, shown.path.clone(), edge, window, cx);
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
