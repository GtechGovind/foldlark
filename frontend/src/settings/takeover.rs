//! The parts of the page "Windows": in place of File Explorer and back, quitting, and the settings file.

use std::io;

use backend_engine::{
    Running,
    explorer::{self, Takeover},
};
use gpui::{AnyElement, Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Task, div, px};

use super::{
    SettingsView,
    controls::{button, switch},
    draw::row,
};
use crate::{
    app::Command,
    ui::{
        text::{t, t_with},
        theme::colors,
    },
    window,
};

type Work = io::Result<Running<Result<(), &'static str>>>;

/// Whether folders open here. `None` while we ask Windows.
#[derive(Default)]
pub struct MainApp {
    state: Option<Takeover>,
    /// Something is being asked or changed.
    work: Option<Task<()>>,
}

impl SettingsView {
    pub(super) fn read_main_app(&mut self, cx: &mut Context<Self>) {
        let Ok(asked) = explorer::state() else { return };
        self.main_app.work = Some(cx.spawn(async move |view, cx| {
            let state = asked.next().await;
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| {
                view.main_app = MainApp { state, work: None };
                cx.notify();
            });
        }));
    }

    pub(super) fn main_app(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let state = self.main_app.state;
        let (words, color) = match state {
            None => ("settings.takeover.reading", colors.muted),
            Some(Takeover::Off) => ("settings.takeover.off", colors.muted),
            Some(Takeover::On) => ("settings.takeover.on", colors.success),
            Some(Takeover::Broken) => ("settings.takeover.broken", colors.danger),
        };
        let view = cx.weak_entity();
        let change = move |is_on: bool, _: &mut gpui::Window, cx: &mut gpui::App| {
            let work = if is_on { explorer::take_over } else { explorer::give_back };
            let _ = view.update(cx, |view, cx| view.take_over(work, cx));
        };
        let control = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().text_size(px(13.)).text_color(color).child(t(words)))
            .child(switch(t(label), state.is_some_and(|state| state != Takeover::Off), change, cx));
        // The switch alone would hide that something is wrong, so both ways out are shown.
        let repair = (state == Some(Takeover::Broken)).then(|| {
            div()
                .py(px(4.))
                .flex()
                .flex_wrap()
                .justify_end()
                .gap(px(8.))
                .child(
                    button(None, "settings.takeover.repair", t("settings.takeover.repair"), cx)
                        .on_click(cx.listener(|view, _, _, cx| view.take_over(explorer::take_over, cx))),
                )
                .child(
                    button(None, "settings.takeover.back", t("settings.takeover.back"), cx)
                        .on_click(cx.listener(|view, _, _, cx| view.take_over(explorer::give_back, cx))),
                )
        });
        div().child(row(t(label), control)).children(repair).into_any_element()
    }

    /// Takes over or gives back, and then shows how it really is.
    fn take_over(&mut self, work: fn() -> Work, cx: &mut Context<Self>) {
        // One change after the other.
        if self.main_app.work.is_some() {
            return;
        }
        let Ok(work) = work() else { return window::tell("settings.takeover.failed", cx) };
        self.main_app.work = Some(cx.spawn(async move |view, cx| {
            let done = work.next().await;
            let _ = view.update(cx, |view, cx| {
                view.main_app.work = None;
                if !matches!(done, Some(Ok(()))) {
                    window::tell("settings.takeover.failed", cx);
                }
                view.read_main_app(cx);
            });
        }));
        cx.notify();
    }

    /// Tells Windows about the setting. When it says no, the setting goes back as well.
    pub(super) fn start_with_windows(&mut self, is_on: bool, cx: &mut Context<Self>) {
        // Such as after all settings were set back.
        if crate::app::is_portable(cx) {
            return;
        }
        let asked = explorer::start_with_windows(is_on);
        cx.spawn(async move |view, cx| {
            let done = match asked {
                Ok(asked) => asked.next().await,
                Err(_) => None,
            };
            if matches!(done, Some(Ok(()))) {
                return;
            }
            let _ = view.update(cx, |view, cx| {
                view.now.start_with_windows = !is_on;
                crate::app::change_settings(move |settings| settings.start_with_windows = !is_on, cx);
                window::tell("settings.takeover.failed", cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn quit(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let quit = button(None, "settings.quit.do", t(label), cx).on_click(cx.listener(|view, _, window, cx| {
            (view.run.clone())(Command::QuitFully, window, cx);
        }));
        row(t(label), quit).into_any_element()
    }

    pub(super) fn version(&self, label: &'static str) -> AnyElement {
        row(t_with(label, env!("CARGO_PKG_VERSION")), div()).into_any_element()
    }

    pub(super) fn settings_file(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let open = button(None, "settings.file.open", t(label), cx).on_click(cx.listener(|view, _, window, cx| {
            (view.run.clone())(Command::EditSettingsFile, window, cx);
        }));
        row(t(label), open).into_any_element()
    }

    pub(super) fn reset_all(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        if !self.asks_reset {
            let ask = button(None, "settings.reset", t("settings.reset"), cx);
            return row(t(label), ask.on_click(cx.listener(|view, _, _, cx| view.ask_reset(true, cx))))
                .into_any_element();
        }
        let answers = div()
            .flex()
            .gap(px(8.))
            .child(
                button(None, "settings.reset", t("settings.reset.sure"), cx)
                    .text_color(colors(cx).danger)
                    .on_click(cx.listener(|view, _, _, cx| view.reset(cx))),
            )
            .child(
                button(None, "settings.reset.cancel", t("settings.reset.cancel"), cx)
                    .on_click(cx.listener(|view, _, _, cx| view.ask_reset(false, cx))),
            );
        row(t("settings.reset.sure"), answers).into_any_element()
    }

    fn ask_reset(&mut self, asks: bool, cx: &mut Context<Self>) {
        self.asks_reset = asks;
        cx.notify();
    }
}
