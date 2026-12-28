//! The end of the app. There is no other way out, so that it never ends in the middle of a file.
//!
//! Work with files is finished or stopped first: a half written file must go, and a program that ends inside a file
//! operation of Windows slows down those of every other program.

use std::time::Duration;

use gpui::{App, Window, prelude::*};
use gpui_component::WindowExt;

use crate::{
    sharing, transfers,
    transfers::{
        confirm::{WIDTH, body},
        parts::{question, sheet},
    },
    ui::{controls::text_button, text::t, theme::colors},
};

/// How often to look whether stopped work has ended, before the windows close without it.
const STOP_LIMIT: u32 = 60;
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// Whether files are copied, moved, deleted, sent or received, in any window or without one.
pub fn is_working(cx: &App) -> bool {
    transfers::is_working(cx) || sharing::is_working(cx)
}

/// Ends the app when nothing is at work. False when it goes on.
pub fn quit_if_idle(cx: &mut App) -> bool {
    let is_idle = !is_working(cx);
    if is_idle {
        cx.quit();
    }
    is_idle
}

/// Ends the app for the user. Running work is stopped only after a clear yes.
pub fn quit(window: &mut Window, cx: &mut App) {
    if quit_if_idle(cx) {
        return;
    }
    let safe = cx.focus_handle();
    let focus = safe.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let (title, why) = (t("transfers.quit"), t("transfers.quit.why"));
        let head = question("warning", colors(cx).danger, title.into(), why.into(), cx);
        let no = text_button("transfers-stay", t("transfers.quit.no"), true, cx)
            .track_focus(&safe)
            .debug_selector(|| "transfers-stay".into())
            .on_click(|_, window, cx| window.close_dialog(cx));
        let yes = text_button("transfers-quit", t("transfers.quit.yes"), false, cx)
            .debug_selector(|| "transfers-quit".into())
            .on_click(|_, window, cx| {
                window.close_dialog(cx);
                sharing::stop(cx);
                stop_and_quit(cx);
            });
        sheet(dialog, WIDTH, 24., title, body(head, None::<gpui::Div>, [no, yes]), cx)
            .centered()
            .overlay_closable(false)
    });
    focus.focus(window, cx);
}

/// Ends the app as soon as file work has stopped and nothing is sent or received any more.
pub fn stop_and_quit(cx: &mut App) {
    transfers::stop(cx);
    cx.spawn(async move |cx| {
        let mut looks = 0;
        while !cx.update(quit_if_idle) {
            looks += 1;
            if looks == STOP_LIMIT {
                cx.update(close_windows);
            } else if looks > STOP_LIMIT && !cx.update(|cx| cx.windows().is_empty()) {
                // The user has opened the app again, so it stays.
                return;
            }
            cx.background_executor().timer(LOOK_EVERY).await;
        }
    })
    .detach();
}

/// A slow drive may take long to let go. Until then the app goes on without a window.
fn close_windows(cx: &mut App) {
    for window in cx.windows() {
        // One that is closing already is no loss.
        let _ = window.update(cx, |_, window, _| window.remove_window());
    }
}
