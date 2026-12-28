//! Asks what to do when folders should open here, but another program or a stop halfway changed that.

use backend_engine::explorer::{self, Takeover};
use gpui::{App, Div, InteractiveElement, Window};
use gpui_component::WindowExt;

use super::takeover::Work;
use crate::{
    transfers::{
        confirm::{WIDTH, body},
        parts::{question, sheet},
    },
    ui::{controls::text_button, text::t, theme::colors},
    window,
};

/// Looks away from the window, and asks in the window used last. Nothing is changed before the answer.
pub fn check_takeover(cx: &mut App) {
    // Without a thread the next start looks again.
    let Ok(asked) = explorer::state() else { return };
    cx.spawn(async move |cx| {
        if let Some(state) = asked.next().await {
            cx.update(|cx| ask_if_broken(state, cx));
        }
    })
    .detach();
}

fn ask_if_broken(state: Takeover, cx: &mut App) {
    if state == Takeover::Broken {
        window::in_front(ask, cx);
    }
}

fn ask(window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, _, cx| {
        let answer = |id: &'static str, is_main: bool, work: fn() -> Work, cx: &App| {
            text_button(id, t(id), is_main, cx).debug_selector(move || id.into()).on_click(move |_, window, cx| {
                window.close_dialog(cx);
                carry_out(work, cx);
            })
        };
        let back = answer("settings.takeover.back", false, explorer::give_back, cx);
        let repair = answer("settings.takeover.repair", true, explorer::take_over, cx);
        let title = t("settings.takeover.changed");
        let why = t("settings.takeover.changed.why").to_owned();
        let head = question("warning", colors(cx).danger, title.into(), why, cx);
        sheet(dialog, WIDTH, 24., title, body(head, None::<Div>, [back, repair]), cx).centered().overlay_closable(false)
    });
}

fn carry_out(work: fn() -> Work, cx: &mut App) {
    let Ok(work) = work() else { return window::tell("settings.takeover.failed", cx) };
    cx.spawn(async move |cx| {
        if !matches!(work.next().await, Some(Ok(()))) {
            cx.update(|cx| window::tell("settings.takeover.failed", cx));
        }
    })
    .detach();
}

#[cfg(test)]
#[path = "../../tests/unit/settings/repair.rs"]
mod tests;
