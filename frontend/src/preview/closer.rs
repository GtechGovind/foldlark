//! The other ways to look at the shown file: as bytes, as a sheet with its details, and the text in a picture.

use backend_core::{
    logs::{Job, events::PREVIEW_OPEN},
    navigation::is_remote,
};
use gpui::{AnyElement, App, Context, Entity, IntoElement, SharedString, Task, Window, prelude::*};
use gpui_component::button::Button;

use super::{
    Content, Preview,
    bytes::BytesView,
    folder::{FolderLook, ShowFile},
    is_picture,
    sheet::SheetView,
};
use crate::{
    app::{Backend, Command},
    ui::{
        controls::icon_button,
        text::{size, t, t_with},
        theme::colors,
    },
};

/// Shown in place of the file's own look.
pub enum Other {
    Bytes(Entity<BytesView>),
    Sheet(Entity<SheetView>),
}

/// What the user asked for beside the look of the file.
#[derive(Default)]
pub struct Closer {
    pub other: Option<Other>,
    /// Until its first part is here.
    job: Option<Job>,
    /// How reading the text of a picture goes, in place of the facts.
    words: Option<SharedString>,
    reading: Option<Task<()>>,
}

impl Closer {
    pub fn draw(&self) -> Option<AnyElement> {
        Some(match self.other.as_ref()? {
            Other::Bytes(view) => view.clone().into_any_element(),
            Other::Sheet(view) => view.clone().into_any_element(),
        })
    }

    /// The line below the name, when there is something to say.
    pub fn facts(&self, cx: &App) -> Option<String> {
        if let Some(words) = &self.words {
            return Some(words.to_string());
        }
        let Some(Other::Bytes(view)) = &self.other else { return None };
        view.read(cx).size().map(size)
    }
}

impl Preview {
    /// Shows the bytes of the file, or its own look again.
    pub(super) fn turn_bytes(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.as_ref().filter(|shown| can_look_closer(&shown.content)) else { return };
        if matches!(shown.closer.other, Some(Other::Bytes(_))) {
            return self.set_other(None, cx);
        }
        let path = shown.path.clone();
        let view = cx.new(|cx| BytesView::new(path, cx));
        cx.observe(&view, |this, view, cx| {
            let (problem, is_here) = (view.read(cx).problem(), view.read(cx).is_here());
            this.other_moved(problem, is_here, cx);
        })
        .detach();
        self.set_other(Some(Other::Bytes(view)), cx);
    }

    /// Shows the details of the file, or its own look again.
    pub(super) fn turn_sheet(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.as_ref().filter(|shown| can_look_closer(&shown.content)) else { return };
        if matches!(shown.closer.other, Some(Other::Sheet(_))) {
            return self.set_other(None, cx);
        }
        let path = shown.path.clone();
        let view = cx.new(|cx| SheetView::new(path, cx));
        cx.observe(&view, |this, view, cx| {
            let (problem, is_here) = (view.read(cx).problem(), view.read(cx).is_here());
            this.other_moved(problem, is_here, cx);
        })
        .detach();
        self.set_other(Some(Other::Sheet(view)), cx);
    }

    fn set_other(&mut self, other: Option<Other>, cx: &mut Context<Self>) {
        let Some(shown) = &mut self.shown else { return };
        shown.closer.job = other.is_some().then(|| Job::start(PREVIEW_OPEN));
        shown.closer.other = other;
        cx.notify();
    }

    fn other_moved(&mut self, problem: Option<&'static str>, is_here: bool, cx: &mut Context<Self>) {
        let Some(shown) = &mut self.shown else { return };
        if let Some(code) = problem {
            shown.closer.other = None;
            match shown.closer.job.take() {
                Some(job) => job.failed(code),
                None => Job::start(PREVIEW_OPEN).failed(code),
            }
            shown.closer.words = Some(super::panel::problem_text(code).into());
        } else if is_here && let Some(job) = shown.closer.job.take() {
            job.done(None);
        }
        cx.notify();
    }

    /// Puts the text in the picture on the clipboard.
    pub(super) fn copy_words(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = &mut self.shown else { return };
        if !matches!(shown.content, Content::Picture(_)) || !is_picture(&shown.path) || shown.closer.reading.is_some() {
            return;
        }
        let reading = Backend::engine(cx).media.picture_text(shown.path.clone());
        shown.closer.words = Some(t("preview.words.reading").into());
        shown.closer.reading = Some(cx.spawn(async move |this, cx| {
            let found = match reading {
                Ok(reading) => reading.next().await.unwrap_or(Err("read_failed")),
                Err(_) => Err("no_thread"),
            };
            // An error means that the preview has closed.
            let _ = this.update(cx, |this, cx| {
                let Some(shown) = &mut this.shown else { return };
                shown.closer.reading = None;
                let words = match found {
                    Ok(found) => {
                        if !found.text.is_empty() {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(found.text.clone()));
                        }
                        words_for(&found.text, &found.missing)
                    }
                    Err(code) => super::panel::problem_text(code).into(),
                };
                shown.closer.words = Some(words.into());
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The page about a folder, in place of the look of a file.
    pub(super) fn folder_look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.shown.as_ref().map(|shown| shown.path.clone()) else { return };
        let view = cx.new(|cx| FolderLook::new(path, cx));
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&view, window, |this, _, ShowFile(path), window, cx| this.show(path.clone(), window, cx))
            .detach();
        self.set(Content::Folder(view), cx);
        self.arrived();
    }

    /// Returns whether the key did something here.
    pub(super) fn closer_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        match key {
            "b" => self.turn_bytes(cx),
            "i" => self.turn_sheet(cx),
            _ => {
                return match self.shown.as_ref().and_then(|shown| shown.closer.other.as_ref()) {
                    Some(Other::Bytes(view)) => view.update(cx, |view, cx| view.key(key, cx)),
                    Some(Other::Sheet(view)) => view.update(cx, |view, cx| view.key(key, cx)),
                    None => false,
                };
            }
        }
        true
    }

    /// Details are changed in one place, the properties.
    fn properties(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.shown.as_ref().map(|shown| shown.path.clone()) else { return };
        self.hide(cx);
        let run = self.run.clone();
        window.defer(cx, move |window, cx| run(Command::ShowProperties(vec![path]), window, cx));
    }

    /// The buttons at the top for the shown file.
    pub(super) fn closer_buttons(&self, cx: &mut Context<Self>) -> Vec<Button> {
        let Some(shown) = self.shown.as_ref().filter(|shown| can_look_closer(&shown.content)) else {
            return Vec::new();
        };
        let selected = colors(cx).selected;
        let turned = |button: Button, is_on: bool| button.toggled(is_on).when(is_on, |button| button.bg(selected));
        let other = shown.closer.other.as_ref();
        let mut buttons = Vec::new();
        if matches!(other, Some(Other::Sheet(_))) && !is_remote(&shown.path) {
            let change = icon_button("preview-change", "edit", t("action.show_properties"));
            buttons.push(change.on_click(cx.listener(|this, _, window, cx| this.properties(window, cx))));
        }
        if matches!(shown.content, Content::Picture(_)) && is_picture(&shown.path) && other.is_none() {
            let words = icon_button("preview-words", "text-search", t("preview.copy_words"));
            buttons.push(words.on_click(cx.listener(|this, _, _, cx| this.copy_words(cx))));
        }
        let sheet = icon_button("preview-details", "info", t("preview.sheet"))
            .on_click(cx.listener(|this, _, _, cx| this.turn_sheet(cx)));
        let bytes = icon_button("preview-as-bytes", "binary", t("preview.bytes"))
            .on_click(cx.listener(|this, _, _, cx| this.turn_bytes(cx)));
        buttons.push(turned(sheet, matches!(other, Some(Other::Sheet(_)))));
        buttons.push(turned(bytes, matches!(other, Some(Other::Bytes(_)))));
        buttons
    }
}

/// Not for folders, and not for a file that cannot be read at all.
fn can_look_closer(content: &Content) -> bool {
    let is_out_of_reach =
        |code: &str| matches!(code, "cloud_only" | "not_found" | "access_denied" | "in_use" | "folder");
    match content {
        Content::Opening | Content::Folder(_) | Content::Password(_) => false,
        Content::Problem(code) => !is_out_of_reach(code),
        _ => true,
    }
}

/// What to tell after reading a picture.
fn words_for(text: &str, missing: &[String]) -> String {
    let mut words = match text.lines().count() {
        0 if missing.is_empty() => t("preview.words.none").to_string(),
        0 => String::new(),
        1 => t("preview.words.copied_one").to_string(),
        lines => t_with("preview.words.copied", lines),
    };
    if !missing.is_empty() {
        if !words.is_empty() {
            words.push(' ');
        }
        words.push_str(&t_with("preview.words.missing", missing.join(", ")));
    }
    words
}

#[cfg(test)]
#[path = "../../tests/unit/preview/closer.rs"]
mod tests;
