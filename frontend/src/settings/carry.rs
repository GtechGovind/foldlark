//! Settings on several PCs: a file to take along, or a folder that all of them share.

use std::path::{Path, PathBuf};

use backend_engine::Running;
use gpui::{
    AnyElement, Context, Div, IntoElement, ParentElement, PathPromptOptions, StatefulInteractiveElement, Styled, div,
    px,
};

use super::{SettingsView, controls::button, draw::row};
use crate::{
    app::{self, Backend},
    ui::{
        text::t,
        theme::{colors, letters},
    },
    window,
};

const FILE_NAME: &str = "foldlark-settings.json";

impl SettingsView {
    pub(super) fn carry(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let export = button(None, "settings.carry.export", t("settings.carry.export_all"), cx)
            .on_click(cx.listener(|_, _, _, cx| Self::export(cx)));
        let import = button(None, "settings.carry.import", t("settings.carry.import_all"), cx)
            .on_click(cx.listener(|_, _, _, cx| Self::import(cx)));
        row(t(label), controls().child(export).child(import)).into_any_element()
    }

    pub(super) fn shared_folder(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let folder = &self.now.shared_folder;
        let choose = button(None, "settings.share.choose", t("settings.share.choose_one"), cx)
            .on_click(cx.listener(|_, _, _, cx| Self::choose_shared(cx)));
        if folder.is_empty() {
            return row(t(label), choose).into_any_element();
        }
        let stop = button(None, "settings.share.stop", t("settings.share.stop_it"), cx)
            .on_click(cx.listener(|_, _, _, cx| Self::share(None, cx)));
        let path =
            div().min_w_0().truncate().text_size(letters(13., cx)).text_color(colors(cx).muted).child(folder.clone());
        row(t(label), controls().child(path).child(choose).child(stop)).into_any_element()
    }

    fn export(cx: &mut Context<Self>) {
        // Without a folder, Windows opens the one the user chose last.
        let chosen = cx.prompt_for_new_path(Path::new(""), Some(FILE_NAME));
        cx.spawn(async move |_, cx| {
            // Nothing comes when the user closes the question.
            let Ok(Ok(Some(file))) = chosen.await else { return };
            cx.update(|cx| {
                let started = Backend::engine(cx).settings.export(file);
                tell_end(started, |_| Some("settings.carry.exported"), "settings.problem.save", cx);
            });
        })
        .detach();
    }

    fn import(cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
        choose(options, cx, |file, cx| {
            let started = Backend::engine(cx).settings.import(file);
            tell_end(started, |_| Some("settings.carry.imported"), "settings.carry.not_ours", cx);
        });
    }

    fn choose_shared(cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: false, directories: true, multiple: false, prompt: None };
        choose(options, cx, |folder, cx| Self::share(Some(folder), cx));
    }

    fn share(folder: Option<PathBuf>, cx: &mut gpui::App) {
        let started = Backend::engine(cx).settings.share(folder);
        let words = |done: backend_engine::settings::Exchanged| done.kept_copy.then_some("settings.share.kept_copy");
        tell_end(started, words, "settings.share.failed", cx);
    }
}

fn controls() -> Div {
    div().min_w_0().flex().flex_wrap().items_center().justify_end().gap(px(8.))
}

fn choose(options: PathPromptOptions, cx: &mut Context<SettingsView>, then: fn(PathBuf, &mut gpui::App)) {
    let chosen = cx.prompt_for_paths(options);
    cx.spawn(async move |_, cx| {
        let Ok(Ok(Some(paths))) = chosen.await else { return };
        if let Some(path) = paths.into_iter().next() {
            cx.update(|cx| then(path, cx));
        }
    })
    .detach();
}

/// Shows what changed, and says how it went.
fn tell_end<T: Send + 'static>(
    started: std::io::Result<Running<Result<T, &'static str>>>,
    done: fn(T) -> Option<&'static str>,
    failed: &'static str,
    cx: &mut gpui::App,
) {
    let Ok(started) = started else { return window::tell("window.busy", cx) };
    cx.spawn(async move |cx| {
        let end = started.next().await;
        cx.update(|cx| {
            app::settings_changed(cx);
            let words = match end {
                Some(Ok(end)) => done(end),
                Some(Err(_)) | None => Some(failed),
            };
            if let Some(words) = words {
                window::tell(words, cx);
            }
        });
    })
    .detach();
}
