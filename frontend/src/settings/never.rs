//! What Home never suggests, on the page "Start and Home".

use backend_core::home::Never;
use backend_engine::Running;
use gpui::{
    AnyElement, Context, IntoElement, ParentElement, PathPromptOptions, StatefulInteractiveElement, Styled, div,
};

use super::{SettingsView, controls::button, draw::row};
use crate::{
    app::Backend,
    ui::text::{t, t_with},
    window,
};

/// The rules with the names to show, oldest first.
#[derive(Default)]
pub struct NeverList(Vec<(Never, String)>);

impl SettingsView {
    pub(super) fn read_never(&mut self, cx: &mut Context<Self>) {
        let home = Backend::engine(cx).home;
        let name = |rule: &Never| match rule {
            Never::Item(path) | Never::Folder(path) => path.to_string_lossy().into_owned(),
            // A removed app has no name any more. Its id is all that is left.
            Never::App(id) => home.app_name(id).unwrap_or_else(|| id.clone()),
            Never::FileType(ending) => t_with("settings.never.type", ending.to_uppercase()),
        };
        self.never.0 = home.never_rules().into_iter().map(|rule| (rule.clone(), name(&rule))).collect();
        cx.notify();
    }

    pub(super) fn never_list(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.never.0.iter().map(|(rule, name)| {
            let rule = rule.clone();
            let remove = button(None, "settings.never.remove", t_with("settings.never.remove_what", name), cx)
                .on_click(cx.listener(move |view, _, _, cx| {
                    let saving = Backend::engine(cx).home.suggest_again(&rule);
                    view.after_rule(saving, cx);
                }));
            div()
                .flex()
                .items_center()
                .min_h(gpui::px(46.))
                .gap(gpui::px(16.))
                .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                .child(remove)
        });
        let add = button(Some("plus"), "settings.never.add", t("settings.never.add"), cx)
            .on_click(cx.listener(|view, _, _, cx| view.add_never(cx)));
        div().children(rows).child(row(t(label), add)).into_any_element()
    }

    fn add_never(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: false, directories: true, multiple: true, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn(async move |view, cx| {
            // Nothing comes when the user closes the question.
            let Ok(Ok(Some(folders))) = chosen.await else { return };
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| {
                for folder in folders {
                    let saving = Backend::engine(cx).home.never_suggest(Never::Folder(folder));
                    view.after_rule(saving, cx);
                }
            });
        })
        .detach();
    }

    /// The rule counts already. Shows it, and tells when it could not be saved.
    fn after_rule(&mut self, saving: std::io::Result<Running<&'static str>>, cx: &mut Context<Self>) {
        self.read_never(cx);
        let Ok(saving) = saving else { return window::tell("settings.problem.save", cx) };
        cx.spawn(async move |view, cx| {
            let problem = saving.next().await;
            let _ = view.update(cx, |view, cx| {
                view.read_never(cx);
                if problem.is_some() {
                    window::tell("settings.problem.save", cx);
                }
            });
        })
        .detach();
    }
}
