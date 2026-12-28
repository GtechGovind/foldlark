//! The one screen of the first start. It asks for what most people decide once, and skipping it changes nothing.

use std::io;

use backend_core::settings::{Settings, Theme};
use backend_engine::{Running, explorer, explorer_import::import};
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    Role, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::WindowExt;

use super::{
    controls::switch,
    draw::{row, wide_row},
};
use crate::{
    app::{self, Backend},
    transfers::sheet,
    ui::{
        controls::{choice, text_button},
        text::t,
        theme::letters,
    },
    window,
};

const WIDTH: f32 = 520.;
const THEMES: [(Theme, &str); 3] =
    [(Theme::Automatic, "settings.automatic"), (Theme::Light, "settings.light"), (Theme::Dark, "settings.dark")];

/// What was chosen so far. Nothing of it counts before "Start".
struct FirstRun {
    theme: Theme,
    main_app: bool,
    /// Pins and options of File Explorer.
    from_explorer: bool,
    start_with_windows: bool,
    look_for_updates: bool,
    /// Of the main button, so that Enter goes on at once.
    focus: FocusHandle,
}

/// Shows the screen in the window used last, once in the life of the settings.
pub fn show_first_run(cx: &mut App) {
    if Backend::engine(cx).settings.read(|settings| settings.welcomed) {
        return;
    }
    window::in_front(
        |window, cx| {
            // Before the answer, so that nobody is asked twice, whatever happens then.
            app::change_settings(|settings| settings.welcomed = true, cx);
            open(window, cx);
        },
        cx,
    );
}

fn open(window: &mut Window, cx: &mut App) {
    let page = cx.new(|cx| FirstRun {
        theme: Backend::engine(cx).settings.read(|settings| settings.theme),
        main_app: false,
        from_explorer: false,
        start_with_windows: false,
        look_for_updates: false,
        focus: cx.focus_handle(),
    });
    let focus = page.read(cx).focus.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        sheet(dialog, WIDTH, 28., t("first_run.title"), page.clone(), cx).centered().overlay_closable(false)
    });
    focus.focus(window, cx);
}

impl Render for FirstRun {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let set = |change: fn(&mut Self, bool)| {
            let this = this.clone();
            move |is_on: bool, _: &mut Window, cx: &mut App| change_page(&this, |page| change(page, is_on), cx)
        };
        let choose = {
            let this = this.clone();
            move |theme: Theme, _: &mut Window, cx: &mut App| change_page(&this, |page| page.theme = theme, cx)
        };
        let updates = Backend::engine(cx).updates.are_possible().then(|| {
            let look = switch(
                t("settings.look_for_updates"),
                self.look_for_updates,
                set(|page, is_on| page.look_for_updates = is_on),
                cx,
            );
            row(t("settings.look_for_updates"), look)
        });
        // An app that runs from a folder changes nothing in Windows.
        let of_windows = (!app::is_portable(cx)).then(|| {
            let main_app = switch(t("settings.takeover"), self.main_app, set(|page, is_on| page.main_app = is_on), cx);
            let starts = switch(
                t("settings.start_with_windows"),
                self.start_with_windows,
                set(|page, is_on| page.start_with_windows = is_on),
                cx,
            );
            div().child(row(t("settings.takeover"), main_app)).child(row(t("settings.start_with_windows"), starts))
        });
        div()
            .child(
                div()
                    .id("first-run-title")
                    .debug_selector(|| "first-run-title".into())
                    .role(Role::Heading)
                    .aria_label(t("first_run.title"))
                    .pb(px(14.))
                    .text_size(letters(24., cx))
                    .font_weight(FontWeight(680.))
                    .child(t("first_run.title")),
            )
            .child(wide_row(t("settings.theme"), choice("settings.theme", self.theme, THEMES, choose, cx)))
            .child(row(
                t("settings.import.at_start"),
                switch(
                    t("settings.import.at_start"),
                    self.from_explorer,
                    set(|page, is_on| page.from_explorer = is_on),
                    cx,
                ),
            ))
            .children(of_windows)
            .children(updates)
            .child(
                div()
                    .pt(px(20.))
                    .flex()
                    .justify_end()
                    .gap(px(10.))
                    .child(
                        text_button("first-run-skip", t("first_run.skip"), false, cx)
                            .debug_selector(|| "first-run-skip".into())
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        text_button("first-run-start", t("first_run.start"), true, cx)
                            .track_focus(&self.focus)
                            .debug_selector(|| "first-run-start".into())
                            .on_click(cx.listener(|page, _, window, cx| {
                                page.apply(cx);
                                window.close_dialog(cx);
                            })),
                    ),
            )
    }
}

impl FirstRun {
    fn apply(&self, cx: &mut App) {
        let (theme, starts, looks) = (self.theme, self.start_with_windows, self.look_for_updates);
        app::change_settings(
            move |settings: &mut Settings| {
                settings.theme = theme;
                settings.start_with_windows = starts;
                settings.look_for_updates = looks;
            },
            cx,
        );
        app::updates::window_opened(cx);
        if self.from_explorer {
            bring_over(cx);
        }
        // One after the other: both put a copy of the program into its place.
        let (main_app, starts) = (self.main_app, self.start_with_windows);
        cx.spawn(async move |cx| {
            let start = starts && !is_done(explorer::start_with_windows(true)).await;
            let take = main_app && !is_done(explorer::take_over()).await;
            cx.update(|cx| {
                if start {
                    app::change_settings(|settings| settings.start_with_windows = false, cx);
                }
                if start || take {
                    window::tell("settings.takeover.failed", cx);
                }
            });
        })
        .detach();
    }
}

/// The same as the button on the page "Windows".
fn bring_over(cx: &mut App) {
    let engine = Backend::engine(cx);
    let work = import(&engine.home, &engine.settings);
    cx.spawn(async move |cx| {
        let done = match work {
            Ok(work) => matches!(work.next().await, Some(Ok(_))),
            Err(_) => false,
        };
        cx.update(|cx| {
            app::follow_changes(cx);
            if !done {
                window::tell("settings.import.failed", cx);
            }
        });
    })
    .detach();
}

async fn is_done(work: io::Result<Running<Result<(), &'static str>>>) -> bool {
    match work {
        Ok(work) => matches!(work.next().await, Some(Ok(()))),
        Err(_) => false,
    }
}

fn change_page(page: &Entity<FirstRun>, change: impl FnOnce(&mut FirstRun), cx: &mut App) {
    page.update(cx, |page, cx| {
        change(page);
        cx.notify();
    });
}

#[cfg(test)]
#[path = "../../tests/unit/settings/first_run.rs"]
mod tests;
