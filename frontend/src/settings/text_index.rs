//! The index of text on the page "Search": its folders, its state, what it saves, and how to delete it.

use backend_core::search::WaitsFor;
use backend_engine::search::TextIndexState;
use gpui::{
    AnyElement, Context, IntoElement, ParentElement, PathPromptOptions, StatefulInteractiveElement, Styled, div, px,
};

use super::{SettingsView, controls::button, draw::row};
use crate::{
    app::Backend,
    ui::{
        text::{number, size, t, t_with},
        theme::{colors, letters},
    },
};

impl SettingsView {
    pub(super) fn text_folders(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.now.text_index_folders.iter().map(|folder| {
            let gone = folder.clone();
            let remove =
                button(None, "settings.text_index.remove", t_with("settings.text_index.remove_what", folder), cx)
                    .on_click(cx.listener(move |view, _, _, cx| {
                        let gone = gone.clone();
                        view.change(move |settings| settings.text_index_folders.retain(|folder| *folder != gone), cx);
                    }));
            div()
                .flex()
                .items_center()
                .min_h(px(46.))
                .gap(px(16.))
                .child(div().flex_1().min_w_0().truncate().child(folder.clone()))
                .child(remove)
        });
        let add = button(Some("plus"), "settings.text_index.add", t("settings.text_index.add"), cx)
            .on_click(cx.listener(|view, _, _, cx| view.ask_for_text_folders(cx)));
        div().children(rows).child(row(t(label), add)).into_any_element()
    }

    fn ask_for_text_folders(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: false, directories: true, multiple: true, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn(async move |view, cx| {
            // Nothing comes when the user closes the question.
            let Ok(Ok(Some(folders))) = chosen.await else { return };
            let folders: Vec<String> = folders.iter().filter_map(|folder| folder.to_str().map(String::from)).collect();
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| view.add_text_folders(folders, cx));
        })
        .detach();
    }

    pub(super) fn add_text_folders(&mut self, folders: Vec<String>, cx: &mut Context<Self>) {
        let add = move |settings: &mut backend_core::settings::Settings| {
            for folder in &folders {
                if !settings.text_index_folders.contains(folder) {
                    settings.text_index_folders.push(folder.clone());
                }
            }
        };
        self.change(add, cx);
    }

    /// `stored` says plainly what is kept.
    pub(super) fn text_index_state(&self, stored: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let info = self.index.text.as_ref();
        let files = number(info.map_or(0, |info| info.files) as usize);
        let state = match info.map(|info| info.state) {
            _ if !self.now.text_index => None,
            _ if self.now.text_index_folders.is_empty() => Some(t("settings.text_index.none").to_string()),
            None | Some(TextIndexState::Off | TextIndexState::Starting) => {
                Some(t("settings.text_index.starting").to_string())
            }
            Some(TextIndexState::Reading) => Some(t_with("settings.text_index.reading", files)),
            Some(TextIndexState::Ready) => Some(t_with("settings.text_index.files", files)),
            Some(TextIndexState::Waiting(WaitsFor::Power)) => Some(t("settings.text_index.on_battery").to_string()),
            Some(TextIndexState::Waiting(WaitsFor::Quiet)) => Some(t("settings.text_index.busy").to_string()),
            Some(TextIndexState::Unavailable) => Some(t("settings.text_index.unavailable").to_string()),
        };
        let disk = info.map_or(0, |info| info.disk);
        let delete = button(Some("trash"), "settings.text_index.delete", t("settings.text_index.delete"), cx).on_click(
            cx.listener(|view, _, _, cx| {
                view.change(|settings| settings.text_index = false, cx);
                Backend::engine(cx).search.forget_text();
                view.index.is_deleting_text = true;
                view.read_index(cx);
            }),
        );
        let disk = (disk > 0).then(|| {
            let control = div().flex().items_center().gap(px(16.)).child(size(disk)).child(delete);
            row(t("settings.text_index.disk"), control)
        });
        let stored = div().py(px(8.)).text_size(letters(13., cx)).text_color(colors(cx).muted).child(t(stored));
        div().children(state.map(|state| row(state, div()))).children(disk).child(stored).into_any_element()
    }
}
