//! Photos in the settings: where they are, where new ones go, and the choice in Windows' AutoPlay.

use std::path::PathBuf;

use backend_engine::explorer;
use gpui::{
    AnyElement, Context, IntoElement, ParentElement, PathPromptOptions, StatefulInteractiveElement, Styled, Task, div,
    px,
};

use super::{
    SettingsView,
    controls::{button, switch},
    draw::row,
};
use crate::{
    app::Backend,
    ui::{
        text::{t, t_with},
        theme::colors,
    },
    window,
};

/// Whether Windows offers our app for cameras. It is asked, because other programs can change it.
#[derive(Default)]
pub struct AutoPlay {
    is_on: bool,
    /// Something is being asked or changed.
    work: Option<Task<()>>,
}

impl SettingsView {
    pub(super) fn photo_folders(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let chosen = &self.now.photo_folders;
        let rows: Vec<_> = if chosen.is_empty() {
            // Windows' own folder counts until the user chooses one.
            let engine = Backend::engine(cx);
            let usual = engine.photos.folders(&engine.settings);
            usual.iter().map(|folder| path_row(folder.display().to_string(), None, cx)).collect()
        } else {
            chosen
                .iter()
                .map(|folder| {
                    let gone = folder.clone();
                    let spoken = t_with("settings.photo_folders.remove_what", folder);
                    let remove = button(None, "settings.photo_folders.remove", spoken, cx).on_click(cx.listener(
                        move |view, _, _, cx| {
                            let gone = gone.clone();
                            view.change(move |settings| settings.photo_folders.retain(|one| *one != gone), cx);
                        },
                    ));
                    path_row(folder.clone(), Some(remove.into_any_element()), cx)
                })
                .collect()
        };
        let add = button(Some("plus"), "settings.photo_folders.add", t("settings.photo_folders.add"), cx).on_click(
            cx.listener(|view, _, _, cx| {
                view.ask_folders(
                    true,
                    |view, folders, cx| {
                        let engine = Backend::engine(cx);
                        let usual = engine.photos.folders(&engine.settings);
                        view.change(move |settings| settings.add_photo_folders(&usual, &folders), cx);
                    },
                    cx,
                );
            }),
        );
        div().child(row(t(label), add)).children(rows).into_any_element()
    }

    pub(super) fn import_folder(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let engine = Backend::engine(cx);
        let folder = engine.photos.import_folder(&engine.settings);
        let change = button(None, "settings.import_folder.change", t("settings.import_folder.change"), cx).on_click(
            cx.listener(|view, _, _, cx| {
                view.ask_folders(
                    false,
                    |view, folders, cx| {
                        let Some(folder) = folders.into_iter().next() else { return };
                        let folder = folder.to_string_lossy().into_owned();
                        view.change(move |settings| settings.import_folder.clone_from(&folder), cx);
                    },
                    cx,
                );
            }),
        );
        let path = folder.map(|folder| path_row(folder.display().to_string(), None, cx));
        div().child(row(t(label), change)).children(path).into_any_element()
    }

    fn ask_folders(
        &mut self,
        many: bool,
        then: impl FnOnce(&mut Self, Vec<PathBuf>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let options = PathPromptOptions { files: false, directories: true, multiple: many, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn(async move |view, cx| {
            // Nothing comes when the user closes the question.
            let Ok(Ok(Some(folders))) = chosen.await else { return };
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| then(view, folders, cx));
        })
        .detach();
    }

    pub(super) fn read_autoplay(&mut self, cx: &mut Context<Self>) {
        // Without a thread it shows as off, and pressing it tries again.
        let Ok(asked) = explorer::is_in_autoplay() else { return };
        self.autoplay.work = Some(cx.spawn(async move |view, cx| {
            let is_on = asked.next().await.unwrap_or(false);
            let _ = view.update(cx, |view, cx| {
                view.autoplay = AutoPlay { is_on, work: None };
                cx.notify();
            });
        }));
    }

    pub(super) fn autoplay(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        let change = move |is_on: bool, _: &mut gpui::Window, cx: &mut gpui::App| {
            let _ = view.update(cx, |view, cx| view.set_autoplay(is_on, cx));
        };
        row(t(label), switch(t(label), self.autoplay.is_on, change, cx)).into_any_element()
    }

    /// Asks Windows, and then shows how it really is.
    fn set_autoplay(&mut self, is_on: bool, cx: &mut Context<Self>) {
        // One change after the other.
        if self.autoplay.work.is_some() {
            return;
        }
        let words = t("action.import_photos").into();
        let Ok(work) = explorer::set_autoplay(is_on, words) else {
            return window::tell("settings.takeover.failed", cx);
        };
        self.autoplay.work = Some(cx.spawn(async move |view, cx| {
            let done = work.next().await;
            let _ = view.update(cx, |view, cx| {
                if !matches!(done, Some(Ok(()))) {
                    window::tell("settings.takeover.failed", cx);
                }
                view.read_autoplay(cx);
            });
        }));
        cx.notify();
    }
}

fn path_row(path: String, control: Option<AnyElement>, cx: &gpui::App) -> AnyElement {
    div()
        .flex()
        .items_center()
        .min_h(px(46.))
        .gap(px(16.))
        .child(div().flex_1().min_w_0().truncate().text_color(colors(cx).muted).child(path))
        .children(control)
        .into_any_element()
}
