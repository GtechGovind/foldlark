//! The user's own themes on the page "Look": choosing one, making one and opening its file.

use std::rc::Rc;

use backend_engine::themes::Listed;
use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window,
    div, px,
};

use super::{SettingsView, controls::button, draw::row};
use crate::{
    app::Backend,
    menus::{self, Choice, Menu, Row},
    ui::{
        controls::drop_button,
        text::t,
        theme::{colors, letters},
        theme_file::{OwnTheme, from_colors},
    },
    window,
};

const NONE: &str = "settings.own_theme.none";

impl SettingsView {
    pub(super) fn read_themes(&mut self, cx: &mut Context<Self>) {
        let Ok(reading) = Backend::engine(cx).themes.list() else { return };
        cx.spawn(async move |view, cx| {
            let Some(themes) = reading.next().await else { return };
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| {
                view.themes = themes;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn own_theme(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let file = &self.now.theme_file;
        let chosen = match self.themes.iter().find(|theme| theme.file == *file) {
            Some(theme) => SharedString::from(&theme.name),
            None if file.is_empty() => t(NONE).into(),
            // Being read, or gone. What is in the settings still says which one it is.
            None => SharedString::from(file),
        };
        let (choose, at) = drop_button(label, chosen, cx);
        let choose = choose.on_click(cx.listener(move |view, _, window, cx| {
            menus::open(view.theme_menu(label, cx), at.get(), view.run.clone(), window, cx);
        }));
        let edit = (!file.is_empty()).then(|| {
            button(None, "settings.own_theme.edit", t("settings.own_theme.edit_it"), cx)
                .on_click(cx.listener(|view, _, _, cx| view.edit_theme(cx)))
        });
        let problem = cx.try_global::<OwnTheme>().and_then(|own| own.problem).filter(|_| !file.is_empty());
        let problem = problem.map(|problem| {
            div().text_size(letters(13., cx)).text_color(colors(cx).danger).child(t(problem)).into_any_element()
        });
        let controls =
            div().flex().flex_wrap().items_center().justify_end().gap(px(8.)).children(problem).children(edit);
        row(t(label), controls.child(choose)).into_any_element()
    }

    fn theme_menu(&self, label: &'static str, cx: &mut Context<Self>) -> Menu {
        let page = cx.weak_entity();
        let choice = |work: fn(&mut Self, &Listed, &mut Context<Self>), theme: Listed| {
            let page = page.clone();
            Choice::Do(Rc::new(move |_: &mut Window, cx: &mut App| {
                let _ = page.update(cx, |view, cx| work(view, &theme, cx));
            }))
        };
        let use_theme = |view: &mut Self, theme: &Listed, cx: &mut Context<Self>| {
            let file = theme.file.clone();
            view.change(move |new| new.theme_file = file.clone(), cx);
        };
        let ours = Listed { file: String::new(), name: t(NONE).into() };
        let themes = std::iter::once(&ours).chain(&self.themes).map(|theme| {
            let name = Some(SharedString::from(&theme.name));
            Row { icon: None, name, ..Row::new("", label, choice(use_theme, theme.clone())) }
                .checked(theme.file == self.now.theme_file)
        });
        let new = Row {
            icon: None,
            ..Row::new("", "settings.own_theme.new", choice(|view, _, cx| view.new_theme(cx), ours.clone()))
        };
        Menu::new(vec![themes.collect(), vec![new]])
    }

    /// Starts from the colours in use, so that every one of them is in the file with its name.
    fn new_theme(&mut self, cx: &mut Context<Self>) {
        let theme = from_colors(t("settings.own_theme.name"), colors(cx));
        let Ok(saving) = Backend::engine(cx).themes.save_new(theme) else {
            return window::tell("settings.problem.save", cx);
        };
        cx.spawn(async move |view, cx| {
            let saved = saving.next().await;
            let _ = view.update(cx, |view, cx| {
                let Some(Ok(file)) = saved else { return window::tell("settings.problem.save", cx) };
                view.change(move |new| new.theme_file = file.clone(), cx);
                view.read_themes(cx);
                view.edit_theme(cx);
            });
        })
        .detach();
    }

    fn edit_theme(&mut self, cx: &mut Context<Self>) {
        let engine = Backend::engine(cx);
        let opened = engine.themes.path(&self.now.theme_file).map(|path| engine.shell.open_as_text(path));
        let Some(Ok(opened)) = opened else { return window::tell("settings.own_theme.gone", cx) };
        cx.spawn(async move |_, cx| {
            if opened.next().await.is_some() {
                cx.update(|cx| window::tell("settings.own_theme.gone", cx));
            }
        })
        .detach();
    }
}
