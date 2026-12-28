//! The large preview over the window, opened with Space.

mod archive;
mod bytes;
mod closer;
mod content;
mod cover;
mod fetching;
mod find;
mod folder;
mod header;
mod letters;
mod model;
mod opening;
mod pages;
mod panel;
mod paper;
mod password;
mod picture;
mod pixels;
mod player;
mod scroll_bar;
mod selecting;
mod sheet;
mod sizes;
mod strip;
mod table;
#[cfg(test)]
#[path = "../../tests/unit/preview.rs"]
mod tests;
mod text;
mod tools;
mod tree;
mod written;

pub use cover::Cover;
pub use pixels::{draw, to_image};

use std::time::{Duration, Instant};

use backend_core::{
    items::ItemPath,
    logs::{Job, events::PREVIEW_OPEN},
};
use backend_engine::media::{PictureFacts, Wanted, is_picture};
use gpui::{
    AnyWindowHandle, Context, EventEmitter, FocusHandle, KeyDownEvent, SharedString, Subscription, Task, Window,
};
use gpui_component::WindowExt;

use crate::app::{Backend, Command, FileWork, Run};
use closer::Closer;
use content::Content;
use panel::Kind;
use player::Volume;
use strip::Strip;

/// How many small pictures the strip can show.
pub const AROUND: usize = strip::COUNT;

/// Files that other programs draw as pages. Others may too, but then the panel changes its size.
const PAGES: [&str; 12] = ["doc", "docm", "docx", "odp", "ods", "odt", "ppt", "pptm", "pptx", "xls", "xlsm", "xlsx"];

/// Files that open sooner than this show no placeholder.
const SLOW: Duration = Duration::from_millis(100);
/// Numbers and the way to stop come after this.
const VERY_SLOW: Duration = Duration::from_secs(1);
/// A sound that starts by itself should not frighten anybody.
const USUAL_VOLUME: f32 = 0.7;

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
    volume: Volume,
    _resized: Subscription,
}

struct Shown {
    path: ItemPath,
    name: SharedString,
    content: Content,
    facts: Option<PictureFacts>,
    closer: Closer,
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
            if let Some(shown) = &this.shown {
                shown.content.resize(window, cx);
            }
            cx.notify();
        });
        let volume = Volume::new(USUAL_VOLUME.into());
        Self { run, focus: cx.focus_handle(), shown: None, strip: Strip::default(), volume, _resized: resized }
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
        let opening = Self::fill_from(opening, path.clone(), edge, window, cx);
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
            closer: Closer::default(),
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
        // The letters are for the box, which also takes Escape.
        if key.modifiers.alt || key.modifiers.platform || window.has_focused_input(cx) {
            return;
        }
        if key.modifiers.control {
            if self.shown.as_ref().is_some_and(|shown| shown.content.control(&key.key, window, cx)) {
                cx.stop_propagation();
            }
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
            name if self.closer_key(name, cx) => true,
            name => self.shown.as_ref().is_some_and(|shown| shown.content.key(name, window, cx)),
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
