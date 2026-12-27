//! The large preview over the window, opened with Space.

mod cover;
mod panel;
mod picture;
mod pixels;
mod scroll_bar;
#[cfg(test)]
#[path = "../../tests/unit/preview.rs"]
mod tests;
mod text;

pub use cover::Cover;
pub use pixels::{draw, to_image};

use std::{sync::Arc, time::Duration};

use backend_core::{
    items::ItemPath,
    logs::{Job, events::PREVIEW_OPEN},
};
use backend_engine::media;
use gpui::{
    AnyWindowHandle, Context, Entity, EventEmitter, FocusHandle, KeyDownEvent, SharedString, Subscription, Task,
    Window, prelude::*,
};

use crate::app::{Backend, Command, Run};
use picture::PictureView;
use text::TextView;

/// Files that open sooner than this show no "Opening".
const SLOW: Duration = Duration::from_millis(200);

/// What the window must do for the preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewEvent {
    /// Select the item before this one and show it.
    Previous,
    /// Select the item after this one and show it.
    Next,
}

/// Hidden until [`Preview::show`].
pub struct Preview {
    run: Run,
    focus: FocusHandle,
    shown: Option<Shown>,
    _resized: Subscription,
}

struct Shown {
    path: ItemPath,
    name: SharedString,
    content: Content,
    /// Bytes that are here, and all of them, while a far away file comes in.
    progress: Option<(u64, u64)>,
    /// Ends when there is something to see. Dropping it logs that it was cancelled.
    job: Option<Job>,
    window: AnyWindowHandle,
    /// Gets the keyboard back when the preview closes.
    focus_before: Option<FocusHandle>,
    /// Dropping them cancels the work.
    _opening: Task<()>,
    _slow: Task<()>,
}

enum Content {
    Opening { slow: bool },
    Picture(Entity<PictureView>),
    Text(Entity<TextView>),
    Problem(&'static str),
}

impl EventEmitter<PreviewEvent> for Preview {}

impl Preview {
    pub fn new(run: Run, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let resized = cx.observe_window_bounds(window, |this, window, cx| {
            if let Some(Shown { content: Content::Text(text), .. }) = &this.shown {
                text.update(cx, |text, cx| text.resize(window, cx));
            }
            cx.notify();
        });
        Self { run, focus: cx.focus_handle(), shown: None, _resized: resized }
    }

    /// Shows `path`, or replaces what is shown.
    pub fn show(&mut self, path: ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        let job = Job::start(PREVIEW_OPEN);
        let focus_before = match self.shown.take() {
            Some(old) => old.focus_before,
            None => window.focused(cx),
        };
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let body = panel::body(window);
        let edge = picture::edge(body.size, window);
        let opening = Backend::engine(cx).media.preview(path.clone(), edge, text::columns(body.size.width, window));
        let opening = cx.spawn_in(window, async move |this, cx| {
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
                    }
                    None => this.fail("damaged", cx),
                });
            }
        });
        let slow = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLOW).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(Shown { content: Content::Opening { slow }, .. }) = &mut this.shown {
                    *slow = true;
                    cx.notify();
                }
            });
        });
        self.shown = Some(Shown {
            name: path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned().into(),
            path,
            content: Content::Opening { slow: false },
            progress: None,
            job: Some(job),
            window: window.window_handle(),
            focus_before,
            _opening: opening,
            _slow: slow,
        });
        cx.notify();
    }

    pub fn hide(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.take() else { return };
        cx.notify();
        // The window is busy with the key or click that closes the preview.
        cx.defer(move |cx| {
            // An error means that the window has closed.
            let _ = shown.window.update(cx, |_, window, cx| match &shown.focus_before {
                Some(focus) => window.focus(focus, cx),
                None => window.blur(cx),
            });
        });
    }

    pub fn is_open(&self) -> bool {
        self.shown.is_some()
    }

    fn fill(&mut self, preview: media::Preview, edge: u32, window: &mut Window, cx: &mut Context<Self>) {
        match preview {
            media::Preview::Small(picture) => {
                self.picture(edge, window, cx).update(cx, |view, cx| view.set_small(picture, cx));
            }
            media::Preview::Sharp(picture) => {
                self.picture(edge, window, cx).update(cx, |view, cx| view.set_sharp(picture, cx));
            }
            media::Preview::Progress { done, total } => {
                if let Some(shown) = &mut self.shown {
                    shown.progress = Some((done, total));
                    cx.notify();
                }
            }
            media::Preview::Text(text, rows) => {
                let view = cx.new(|cx| TextView::new(text, rows, window, cx));
                cx.observe(&view, |this, view, cx| {
                    // The file can become unreadable while it is shown.
                    if let Some(code) = view.read(cx).problem() {
                        this.fail(code, cx);
                    }
                    cx.notify();
                })
                .detach();
                self.set(Content::Text(view), cx);
            }
            media::Preview::Problem(code) => self.fail(code, cx),
            // Drawn before it comes here.
            media::Preview::Drawing(_) => {}
        }
    }

    /// The picture on screen, or a new one.
    fn picture(&mut self, edge: u32, window: &mut Window, cx: &mut Context<Self>) -> Entity<PictureView> {
        if let Some(Shown { content: Content::Picture(view), .. }) = &self.shown {
            return view.clone();
        }
        let path = self.shown.as_ref().map(|shown| shown.path.clone()).unwrap_or_default();
        let view = cx.new(|cx| PictureView::new(path, edge, self.run.clone(), window, cx));
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        self.set(Content::Picture(view.clone()), cx);
        view
    }

    fn set(&mut self, content: Content, cx: &mut Context<Self>) {
        let Some(shown) = &mut self.shown else { return };
        shown.content = content;
        if let Some(job) = shown.job.take() {
            job.done(None);
        }
        cx.notify();
    }

    fn fail(&mut self, code: &'static str, cx: &mut Context<Self>) {
        let Some(shown) = &mut self.shown else { return };
        shown.content = Content::Problem(code);
        // Text that fails later was opened well before, so it is a new job.
        shown.job.take().unwrap_or_else(|| Job::start(PREVIEW_OPEN)).failed(code);
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
            return;
        }
        let used = match key.key.as_str() {
            "escape" => {
                self.hide(cx);
                true
            }
            // On a button, Space presses the button.
            "space" if self.focus.is_focused(window) => {
                // The press that opened the preview may still be held down.
                if !event.is_held {
                    self.hide(cx);
                }
                true
            }
            "left" if !key.modifiers.shift => {
                cx.emit(PreviewEvent::Previous);
                true
            }
            "right" if !key.modifiers.shift => {
                cx.emit(PreviewEvent::Next);
                true
            }
            name => match self.shown.as_ref().map(|shown| &shown.content) {
                Some(Content::Picture(view)) => view.update(cx, |view, cx| view.key(name, window, cx)),
                Some(Content::Text(view)) => view.update(cx, |view, cx| view.key(name, cx)),
                _ => false,
            },
        };
        if used {
            cx.stop_propagation();
        }
    }

    /// Opens the file with its own app.
    fn open_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.shown.as_ref().map(|shown| shown.path.clone()) else { return };
        self.hide(cx);
        let run = self.run.clone();
        // The window may be the one that is calling us, so it carries this out afterwards.
        window.defer(cx, move |window, cx| run(Command::Open(vec![path]), window, cx));
    }
}
