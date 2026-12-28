//! From the files that were collected for a disc to the window of Windows that writes them.

use backend_core::{items::ItemPath, navigation::Place};
use backend_engine::burning::Burning;
use gpui::{Context, Div, Window, prelude::*};
use gpui_component::WindowExt;

use super::{MainWindow, going::Step};
use crate::{
    app::Backend,
    transfers::{
        confirm::{WIDTH, body},
        parts::{question, sheet},
    },
    ui::{
        controls::text_button,
        text::{t, t_with},
        theme::colors,
    },
};

/// More names would only make the question longer.
const MOST_NAMES: usize = 3;

impl MainWindow {
    /// Opens Windows' disc burner. When files from earlier wait there too, it asks first, unless `everything` may go.
    pub(super) fn burn(&mut self, items: Vec<ItemPath>, everything: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(burning) = Backend::engine(cx).drives.burn(items, everything) else {
            return self.tell("window.busy", window, cx);
        };
        cx.spawn_in(window, async move |this, cx| {
            let Some(news) = burning.next().await else { return };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| match news {
                Burning::HasOthers { folder, names } => Self::ask_about_others(folder, &names, window, cx),
                Burning::Failed(_) => this.tell("window.burn.failed", window, cx),
            });
        })
        .detach();
    }

    /// Looking first is the safe way, because a disc cannot be unwritten.
    pub(super) fn ask_about_others(folder: ItemPath, names: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let (this, why, safe) = (cx.weak_entity(), t_with("window.burn.others.why", some(names)), cx.focus_handle());
        let focus = safe.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let title = t("window.burn.others");
            let (this, that, folder) = (this.clone(), this.clone(), folder.clone());
            let all = text_button("burn-all", t("window.burn.all"), false, cx)
                .debug_selector(|| "burn-all".into())
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    let _ = this.update(cx, |this, cx| this.burn(Vec::new(), true, window, cx));
                });
            let show = text_button("burn-show", t("window.burn.show"), true, cx)
                .track_focus(&safe)
                .debug_selector(|| "burn-show".into())
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    let place = Place::Folder(folder.clone());
                    // The window may be closing, here and above.
                    let _ = that.update(cx, |this, cx| this.go_to(Step::To(place), window, cx));
                });
            let head = question("disc", colors(cx).accent_text, title.into(), why.clone(), cx);
            sheet(dialog, WIDTH, 24., title, body(head, None::<Div>, [all, show]), cx)
                .centered()
                .overlay_closable(false)
        });
        focus.focus(window, cx);
    }
}

/// Such as "a.txt, b.txt, c.txt and 4 more".
fn some(names: &[String]) -> String {
    let shown = names[..names.len().min(MOST_NAMES)].join(", ");
    match names.len().saturating_sub(MOST_NAMES) {
        0 => shown,
        // The number first, because a name can hold brackets too.
        more => t("window.burn.others.more").replacen("{count}", &more.to_string(), 1).replacen("{}", &shown, 1),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/burning.rs"]
mod tests;
