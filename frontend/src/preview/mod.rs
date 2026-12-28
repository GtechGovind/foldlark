//! The large preview over the window, opened with Space.

mod archive;
mod cover;
mod panel;
mod picture;
mod pixels;
mod scroll_bar;
mod strip;
#[cfg(test)]
#[path = "../../tests/unit/preview.rs"]
mod tests;
mod text;
mod tools;

pub use cover::Cover;
pub use pixels::{draw, to_image};

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use backend_core::{
    items::ItemPath,
    logs::{Job, events::PREVIEW_OPEN},
};
use backend_engine::{
    Running,
    media::{self, Picture, PictureFacts, Wanted, is_picture},
};
use gpui::{
    AnyWindowHandle, AsyncWindowContext, Context, Entity, EventEmitter, FocusHandle, KeyDownEvent, SharedString,
    Subscription, Task, WeakEntity, Window, prelude::*,
};

use crate::app::{Backend, Command, FileWork, Run};
use archive::{ArchiveView, Listing};
use panel::Kind;
use picture::PictureView;
use strip::Strip;
use text::TextView;

/// How many small pictures the strip can show.
pub const AROUND: usize = strip::COUNT;

/// Files that other programs draw as pages. Others may too, but then the panel changes its size.
const PAGES: [&str; 13] =
    ["doc", "docm", "docx", "odp", "ods", "odt", "pdf", "ppt", "pptm", "pptx", "xls", "xlsm", "xlsx"];

/// Files that open sooner than this show no placeholder.
const SLOW: Duration = Duration::from_millis(100);
/// Numbers and the way to stop come after this.
const VERY_SLOW: Duration = Duration::from_secs(1);

/// What the window must do for the preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewEvent {
    /// Select the item before this one and show it.
    Previous,
    /// Select the item after this one and show it.
    Next,
    /// Select this one and show it.
    Go(ItemPath),
}

/// Hidden until [`Preview::show`].
pub struct Preview {
    run: Run,
    focus: FocusHandle,
    shown: Option<Shown>,
    strip: Strip,
    _resized: Subscription,
}

struct Shown {
    path: ItemPath,
    name: SharedString,
    content: Content,
    facts: Option<PictureFacts>,
    /// Until all of it is on screen. A small copy may show before that.
    is_loading: bool,
    is_slow: bool,
    started: Instant,
    /// Bytes that are here, and all of them, while a far away file comes in.
    progress: Option<(u64, u64)>,
    /// Ends when there is something to see. Dropping it logs that it was cancelled.
    job: Option<Job>,
    window: AnyWindowHandle,
    /// Gets the keyboard back when the preview closes.
    focus_before: Option<FocusHandle>,
    /// Dropping them cancels the work.
    opening: Task<()>,
    _slow: Task<()>,
    _facts: Task<()>,
}

enum Content {
    Opening,
    Picture(Entity<PictureView>),
    Text(Entity<TextView>),
    Archive(Entity<ArchiveView>),
    Problem(&'static str),
}

impl Shown {
    /// By its name until it is open, so that the panel does not change its size later.
    fn kind(&self) -> Kind {
        match self.content {
            Content::Picture(_) => Kind::Picture,
            Content::Text(_) | Content::Archive(_) => Kind::Text,
            Content::Opening | Content::Problem(_) if is_shown_as_picture(&self.path) || is_page(&self.path) => {
                Kind::Picture
            }
            Content::Opening | Content::Problem(_) => Kind::Text,
        }
    }
}

/// Whether files with this ending show as a picture, and so belong in the strip.
pub fn is_shown_as_picture(path: &std::path::Path) -> bool {
    is_picture(path) || path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("svg"))
}

/// Whether a program such as Office may draw it.
fn is_page(path: &std::path::Path) -> bool {
    let ending = path.extension().unwrap_or_default();
    PAGES.iter().any(|page| ending.eq_ignore_ascii_case(page))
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
        Self { run, focus: cx.focus_handle(), shown: None, strip: Strip::default(), _resized: resized }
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
        let edge = picture::edge(panel::body(Kind::Picture, window).size, window);
        let columns = text::columns(panel::body(Kind::Text, window).size.width, window, cx);
        let media = Backend::engine(cx).media;
        let opening = media.preview(path.clone(), edge, columns);
        let page_size =
            panel::body(Kind::Picture, window).size.map(|side| (f32::from(side) * window.scale_factor()) as u32);
        let (page_size, shown_path) = ((page_size.width, page_size.height), path.clone());
        let facts = is_picture(&path).then(|| media.picture_facts(path.clone()).ok()).flatten();
        let facts = cx.spawn(async move |this, cx| {
            // Without them the header has only the name.
            let Some(facts) = facts else { return };
            let facts = facts.next().await;
            let _ = this.update(cx, |this, cx| {
                if let Some(shown) = &mut this.shown {
                    shown.facts = facts;
                    cx.notify();
                }
            });
        });
        let opening = cx.spawn_in(window, async move |this, cx| {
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
                    media::Preview::Problem("no_preview") => {
                        let page = media.page(shown_path.clone(), page_size.0, page_size.1);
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
        });
        let slow = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLOW).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(shown) = this.shown.as_mut().filter(|shown| shown.is_loading) {
                    shown.is_slow = true;
                    cx.notify();
                }
            });
        });
        self.shown = Some(Shown {
            name: path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned().into(),
            path,
            content: Content::Opening,
            facts: None,
            is_loading: true,
            is_slow: false,
            started: Instant::now(),
            progress: None,
            job: Some(job),
            window: window.window_handle(),
            focus_before,
            opening,
            _slow: slow,
            _facts: facts,
        });
        cx.notify();
    }

    /// Shows what another program draws, each time more of it is there.
    async fn follow_page(
        this: WeakEntity<Self>,
        page: std::io::Result<Running<Result<Picture, &'static str>>>,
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

    pub fn hide(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.take() else { return };
        self.strip.clear(cx);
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

    /// Files around the shown one, for the small pictures below it.
    pub fn show_around(&mut self, files: Vec<Wanted>, cx: &mut Context<Self>) {
        self.strip.show(files, cx);
        cx.notify();
    }

    /// Stops loading. A small copy that is here already stays.
    fn stop(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = &mut self.shown else { return };
        if matches!(shown.content, Content::Opening) {
            return self.hide(cx);
        }
        (shown.opening, shown.is_loading) = (Task::ready(()), false);
        cx.notify();
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.shown.as_ref().map(|shown| shown.path.clone()) else { return };
        self.hide(cx);
        let run = self.run.clone();
        window.defer(cx, move |window, cx| {
            run(Command::Work(FileWork::Delete { items: vec![path], forever: false }), window, cx);
        });
    }

    /// The panel for sharing takes its place.
    fn share(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.shown.as_ref().map(|shown| shown.path.clone()) else { return };
        self.hide(cx);
        (self.run)(Command::Share(vec![path]), window, cx);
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
                self.arrived();
            }
            media::Preview::Progress { done, total } => {
                if let Some(shown) = self.shown.as_mut().filter(|shown| shown.started.elapsed() >= VERY_SLOW) {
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
                self.arrived();
            }
            media::Preview::Problem(code) => self.fail(code, cx),
            // Made ready before they come here.
            media::Preview::Drawing(_) | media::Preview::Archive(_) => {}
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

    /// Nothing more is loading, so nothing may draw again by itself.
    fn arrived(&mut self) {
        if let Some(shown) = &mut self.shown {
            (shown.is_loading, shown.progress) = (false, None);
        }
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
        (shown.is_loading, shown.progress) = (false, None);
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
                Some(Content::Archive(view)) => view.update(cx, |view, cx| view.key(name, cx)),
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
