//! Folders that ask for a password first, on other PCs and on locked drives: signing in, and the last known list while the other PC is silent.

use backend_core::navigation::Place;
use backend_engine::{bitlocker::Locking, network::Connecting};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled,
    Window, div, px,
};

use super::{FolderView, draw::states::State, sizes::SIDE};
use crate::{
    app::{Backend, Command},
    ui::{
        controls::{component_icon, text_button},
        text::t,
        theme::colors,
    },
};

impl FolderView {
    /// The window of Windows asks for the name and password. Then the folder is opened again.
    pub(super) fn sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Place::Folder(folder) = &self.place else { return };
        let Ok(asked) = Backend::engine(cx).network.sign_in(folder.clone()) else { return };
        self.signing_in = cx.spawn_in(window, async move |this, cx| {
            let Some(ended) = asked.next().await else { return };
            // The pane may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| match ended {
                Connecting::Done => {
                    this.load(window, cx);
                    this.focus(window, cx);
                }
                Connecting::Cancelled => {}
                Connecting::Failed("other_name") => this.ask(Command::Tell("files.sign_in.other_name"), window, cx),
                Connecting::Failed(_) => this.ask(Command::Tell("files.sign_in.failed"), window, cx),
            });
        });
    }

    /// Windows asks for the password of a locked drive. Then the folder is opened again.
    pub(super) fn unlock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Place::Folder(folder) = &self.place else { return };
        let root = folder.ancestors().last().unwrap_or(folder).to_path_buf();
        let Ok(asked) = Backend::engine(cx).drives.unlock(root) else { return };
        self.signing_in = cx.spawn_in(window, async move |this, cx| {
            let Some(ended) = asked.next().await else { return };
            // The pane may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| match ended {
                Locking::Done => {
                    this.load(window, cx);
                    this.focus(window, cx);
                }
                Locking::Failed(_) => this.ask(Command::Tell("window.unlock_failed"), window, cx),
                Locking::Cancelled | Locking::WaitsForWork => {}
            });
        });
    }

    /// Below rows that are from the last time.
    pub(super) fn last_known_note(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let is_waiting = matches!(self.state, State::Loading { .. });
        // A PC that answers at once needs no word about it.
        if !self.rows.is_last_known || self.state == (State::Loading { waited: None }) {
            return None;
        }
        let text = t(if is_waiting { "files.last_known.waiting" } else { "files.last_known" });
        let retry = (!is_waiting).then(|| {
            text_button("retry", t("files.retry"), false, cx).icon(component_icon("refresh")).on_click(cx.listener(
                |this, _, window, cx| {
                    this.load(window, cx);
                    this.focus(window, cx);
                },
            ))
        });
        let note = div()
            .id("last-known")
            .role(Role::Status)
            .aria_label(text)
            .debug_selector(|| "last-known".into())
            .flex_none()
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(self.edge() + SIDE))
            .py(px(10.))
            .child(div().flex_1().min_w_0().truncate().text_color(colors(cx).muted).child(text))
            .children(is_waiting.then(|| self.slow_buttons(cx)))
            .children(retry);
        Some(note.into_any_element())
    }
}
