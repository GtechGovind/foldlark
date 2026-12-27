//! Markdown with its form. Nothing is ever loaded from another computer.

use std::{
    collections::{HashMap, VecDeque},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use backend_core::items::ItemPath;
use backend_engine::media::Preview;
use gpui::{
    App, Context, Entity, ImageCacheError, ImageSource, IntoElement, RenderImage, Role, SharedString, Subscription,
    Task, Window, div, prelude::*, px,
};
use gpui_component::text::{TextView, TextViewState};

use super::{is_shown_as_picture, panel::SIDE, pixels};
use crate::{
    app::{Backend, Command, Run},
    ui::{
        text::{number, t, t_with},
        theme::sizes,
    },
};

/// Pixels of a picture in the text, sharp enough at twice the usual size.
const EDGE: u32 = 1600;
/// More pictures are not loaded.
const MOST_PICTURES: usize = 100;
/// What a key scrolls.
const STEP: f32 = 60.;

/// The pictures of the text, by the name that it gives them.
#[derive(Clone, Default)]
struct Pictures(Arc<Mutex<HashMap<String, Loaded>>>);

#[derive(Clone)]
enum Loaded {
    Waits,
    Here(Arc<RenderImage>),
    /// It is somewhere else, or cannot be read. Its description is shown.
    Never,
}

pub struct WrittenView {
    /// The folder of the file. What it names is looked for from here.
    folder: PathBuf,
    text: SharedString,
    state: Entity<TextViewState>,
    run: Run,
    pictures: Pictures,
    loading: Option<Task<()>>,
    _events: [Subscription; 2],
}

impl WrittenView {
    pub fn new(path: &Path, text: String, run: Run, cx: &mut Context<Self>) -> Self {
        let text = SharedString::from(text);
        let state = cx.new(|cx| TextViewState::markdown(&text, cx).selectable(true).scrollable(true));
        // GPUI keeps drawn pictures in graphics memory until it is told.
        let released = cx.on_release(|this, cx| {
            for (_, picture) in this.pictures.lock().drain() {
                if let Loaded::Here(image) = picture {
                    cx.drop_image(image, None);
                }
            }
        });
        // It is read on another thread, and names its pictures when it is drawn after that.
        let changed = cx.observe(&state, |_, _, cx| cx.notify());
        let folder = path.parent().unwrap_or(path).to_path_buf();
        let pictures = Pictures::default();
        Self { folder, text, state, run, pictures, loading: None, _events: [released, changed] }
    }

    /// The whole text as it is written.
    pub fn all(&self) -> String {
        self.text.to_string()
    }

    pub fn facts(&self) -> String {
        match self.text.split_whitespace().count() {
            1 => t("preview.one_word").into(),
            words => t_with("preview.words", number(words)),
        }
    }

    /// Returns whether the key did something here.
    pub fn key(&self, key: &str, cx: &mut Context<Self>) -> bool {
        self.state.update(cx, |state, cx| {
            let list = state.list_state();
            let screen = (list.viewport_bounds().size.height - px(STEP)).max(px(STEP));
            match key {
                "up" => list.scroll_by(px(-STEP)),
                "down" => list.scroll_by(px(STEP)),
                "pageup" => list.scroll_by(-screen),
                "pagedown" => list.scroll_by(screen),
                "home" => list.scroll_to(gpui::ListOffset::default()),
                "end" => list.scroll_to_end(),
                _ => return false,
            }
            cx.notify();
            true
        })
    }

    /// Loads one picture after the other, as soon as the text has shown that it needs them.
    fn load_pictures(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.loading.is_some() {
            return;
        }
        let mut waiting: VecDeque<String> = {
            let pictures = self.pictures.lock();
            pictures.iter().filter(|(_, is)| matches!(is, Loaded::Waits)).map(|(name, _)| name.clone()).collect()
        };
        if waiting.is_empty() {
            return;
        }
        let (folder, media) = (self.folder.clone(), Backend::engine(cx).media);
        self.loading = Some(cx.spawn_in(window, async move |this, cx| {
            while let Some(name) = waiting.pop_front() {
                let path = beside(&folder, &name).filter(|path| is_shown_as_picture(path));
                let found = match path.and_then(|path| media.first_look(path, EDGE, 1).ok()) {
                    Some(looking) => looking.next().await,
                    None => None,
                };
                let image = match found {
                    Some(Preview::Sharp(picture)) => pixels::to_image(picture),
                    Some(Preview::Drawing(svg)) => {
                        let Ok(drawing) = cx.update(|_, cx| pixels::draw_usual(svg.into(), EDGE, cx)) else { return };
                        drawing.await
                    }
                    _ => None,
                };
                // An error means that the preview has closed.
                let is_open = this.update(cx, |this, cx| {
                    this.pictures.lock().insert(name, image.map_or(Loaded::Never, Loaded::Here));
                    this.state.update(cx, TextViewState::invalidate_inline_layout);
                    cx.notify();
                });
                if is_open.is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.loading = None;
                cx.notify();
            });
        }));
    }

    /// A link opens a page in the browser, a place in this text, or a file beside it.
    fn follow(&self, link: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(name) = link.strip_prefix('#') {
            if let Some(at) = heading(&self.text, name) {
                // Without the place nothing moves.
                let _ = self.state.update(cx, |state, cx| state.reveal_range(at..at, cx));
            }
            return;
        }
        let run = self.run.clone();
        if is_page(link) {
            cx.open_url(link);
        } else if let Some(path) = beside(&self.folder, link) {
            let path = ItemPath::from(path);
            window.defer(cx, move |window, cx| run(Command::Preview(path), window, cx));
        } else {
            window.defer(cx, move |window, cx| run(Command::Tell("preview.no_link"), window, cx));
        }
    }
}

impl Pictures {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Loaded>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The picture that the text calls `name`, if it is here.
    fn source(&self, name: &str) -> ImageSource {
        let mut all = self.lock();
        let is_full = all.len() >= MOST_PICTURES;
        let never = is_full || !is_beside(name);
        let picture = all.entry(name.into()).or_insert(if never { Loaded::Never } else { Loaded::Waits });
        match picture.clone() {
            Loaded::Here(image) => ImageSource::Render(image),
            Loaded::Waits => ImageSource::Custom(Arc::new(|_: &mut Window, _: &mut App| None)),
            Loaded::Never => {
                let failed = |_: &mut Window, _: &mut App| Some(Err(ImageCacheError::Asset("not loaded".into())));
                ImageSource::Custom(Arc::new(failed))
            }
        }
    }
}

/// Links that the browser or the mail program opens. Others could start any program.
fn is_page(link: &str) -> bool {
    let link = link.trim_start().to_ascii_lowercase();
    ["https://", "http://", "mailto:"].iter().any(|start| link.starts_with(start))
}

/// Whether a name can only mean a file on the same drive. A name with a drive, a server or a protocol could reach
/// another computer, and tell it who the user is.
fn is_beside(name: &str) -> bool {
    !name.is_empty() && !name.contains([':', '\0']) && !name.starts_with(['/', '\\'])
}

/// The file that a text in `folder` calls `name`.
fn beside(folder: &Path, name: &str) -> Option<PathBuf> {
    let name = name.split(['#', '?']).next()?;
    let name = decoded(name)?;
    if !is_beside(&name) {
        return None;
    }
    let mut path = folder.to_path_buf();
    for part in Path::new(&name.replace('/', "\\")).components() {
        match part {
            Component::Normal(part) => path.push(part),
            Component::CurDir => {}
            // Not above the drive or the shared folder.
            Component::ParentDir if path.pop() => {}
            _ => return None,
        }
    }
    Some(path)
}

/// `%20` is a space, and so on.
fn decoded(name: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(name.len());
    let mut rest = name.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        let number = after.get(..2).and_then(|digits| std::str::from_utf8(digits).ok());
        match number.and_then(|digits| u8::from_str_radix(digits, 16).ok()).filter(|_| *first == b'%') {
            Some(byte) => {
                bytes.push(byte);
                rest = &after[2..];
            }
            None => {
                bytes.push(*first);
                rest = after;
            }
        }
    }
    String::from_utf8(bytes).ok()
}

/// Where the heading begins that `#name` means: its words in small letters with a line between them.
fn heading(text: &str, name: &str) -> Option<usize> {
    let name = decoded(name)?.to_lowercase();
    let (mut at, mut is_code) = (0, false);
    for line in text.split_inclusive('\n') {
        let words = line.trim();
        if words.starts_with("```") || words.starts_with("~~~") {
            is_code = !is_code;
        }
        if !is_code && words.starts_with('#') {
            let words = words.trim_matches('#').trim().to_lowercase();
            let letters = words.chars().filter(|letter| letter.is_alphanumeric() || " -_".contains(*letter));
            if letters.map(|letter| if letter == ' ' { '-' } else { letter }).eq(name.chars()) {
                return Some(at + line.find(|letter: char| letter.is_alphanumeric()).unwrap_or(0));
            }
        }
        at += line.len();
    }
    None
}

impl Render for WrittenView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.load_pictures(window, cx);
        let (pictures, view, seen) = (self.pictures.clone(), cx.weak_entity(), cx.weak_entity());
        let text = TextView::new(&self.state)
            .size_full()
            .image_source(move |name| pictures.source(name))
            .on_link_click(move |link, _, window, cx| {
                // The preview may be closing.
                let _ = view.update(cx, |view, cx| view.follow(link, window, cx));
            });
        // The text says while it is drawn which pictures it needs.
        window.defer(cx, move |window, cx| {
            // The preview may be closing.
            let _ = seen.update(cx, |view, cx| view.load_pictures(window, cx));
        });
        div()
            .id("preview-written")
            .debug_selector(|| "preview-written".into())
            .role(Role::Document)
            .aria_label(t("preview.text"))
            .size_full()
            .px(px(SIDE))
            .text_size(px(sizes(cx).text))
            .child(text)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/written.rs"]
pub mod tests;
