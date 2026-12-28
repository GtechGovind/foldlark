//! The drive is gone or full, so the whole work had to stop: what is done, and a way to go on.

use backend_core::navigation::is_remote;
use backend_engine::operations::Task;
use gpui::{App, WeakEntity, Window, div, prelude::*};
use gpui_component::{WindowExt, dialog::DialogId};

use super::{
    Transfers, Work,
    confirm::{WIDTH, body},
    parts::{bar, part, question, sheet},
    words,
};
use crate::{
    app::Command,
    ui::{
        controls::text_button,
        text::{number, t},
        theme::colors,
    },
};

/// Where Windows shows what can be removed from a drive.
const STORAGE_PAGE: &str = "ms-settings:storagesense";

/// Whether the end of `work` needs more than a line in the panel.
pub fn needs_dialog(work: &Work) -> bool {
    let is_on_server = matches!(&work.task, Task::Copy { to, .. } | Task::Move { to, .. } if is_remote(to));
    // Windows cannot make room on a server.
    matches!(work.summary.problem, Some("drive_gone" | "disk_full"))
        && !is_on_server
        && work.again.is_some()
        && work.progress.items_total > 0
}

/// Escape leaves it in the panel, where it can be tried again later.
pub fn open(view: WeakEntity<Transfers>, work: &Work, window: &mut Window, cx: &mut App) -> DialogId {
    let id = work.id;
    let is_full = work.summary.problem == Some("disk_full");
    let done = words::fill(
        "transfers.stopped.done",
        &[&number(work.progress.items_done as usize), &number(work.progress.items_total as usize)],
    );
    let part = part(&work.progress);
    window.open_dialog(cx, move |dialog, _, cx| {
        let (icon, title, way_on, go_on) = if is_full {
            ("drive", "transfers.stopped.full", "transfers.stopped.full.why", "transfers.stopped.free_up")
        } else {
            ("unplugged", "transfers.stopped.gone", "transfers.stopped.gone.why", "transfers.stopped.again")
        };
        let head = question(icon, colors(cx).accent_text, t(title).into(), format!("{done} {}", t(way_on)), cx);
        let (stop, on) = (view.clone(), view.clone());
        let stop = text_button("transfers-give-up", t("transfers.stop"), false, cx)
            .debug_selector(|| "transfers-give-up".into())
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                // The window may be closing.
                let _ = stop.update(cx, |view, cx| view.close(id, window, cx));
            });
        let on = text_button("transfers-go-on", t(go_on), true, cx)
            .debug_selector(|| "transfers-go-on".into())
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                // The window may be closing.
                let _ = on.update(cx, |view, cx| {
                    let again = view.work(id).and_then(|work| work.again.clone());
                    if is_full {
                        (view.run)(Command::OpenSettingsPage(STORAGE_PAGE), window, cx);
                    } else if let Some(task) = again {
                        view.instead(id, (*task).clone(), cx);
                    }
                });
            });
        let bar = div().child(bar(part, 6., cx));
        sheet(dialog, WIDTH, 24., t(title), body(head, Some(bar), [stop, on]), cx).centered().overlay_closable(false)
    })
}
