//! Opens a server: signs in, asks what must be asked, and then shows its folder.

pub(super) mod ask;
pub(super) mod form;
mod parts;
#[cfg(test)]
#[path = "../../../tests/unit/window/servers.rs"]
mod tests;

use std::time::Duration;

use backend_core::navigation::{Place, split_remote};
use backend_engine::remote::Connected;
use gpui::{Context, FutureExt, Task, Window};
use gpui_component::{WindowExt, dialog::DialogId};

use super::{MainWindow, going::Step};
use crate::app::{Arrive, Backend};

/// Most servers answer sooner, and then a dialog would only flash.
const PATIENCE: Duration = Duration::from_millis(400);

/// The one server that is being asked now.
#[derive(Default)]
pub struct Connecting {
    /// Dropping it stops the question.
    job: Option<Task<()>>,
    /// Says that it takes a while, with a way to stop.
    dialog: Option<DialogId>,
}

impl MainWindow {
    pub(super) fn open_server(&mut self, name: String, then: Arrive, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_connecting(window, cx);
        let remote = Backend::engine(cx).remote;
        // From an old tab or pin. It works again once the server is back on the list.
        if remote.server(&name).is_none() {
            return form::open(cx.weak_entity(), Some(&name), window, cx);
        }
        let Ok(answer) = remote.connect(&name) else { return self.tell("window.busy", window, cx) };
        self.connecting.job = Some(cx.spawn_in(window, async move |this, cx| {
            let soon = answer.next().with_timeout(PATIENCE, cx.background_executor()).await;
            let answer = match soon {
                Ok(answer) => answer,
                Err(_) => {
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.connecting.dialog = Some(ask::wait(cx.weak_entity(), &name, window, cx));
                    });
                    answer.next().await
                }
            };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                this.stop_connecting(window, cx);
                this.server_answered(name, then, answer.unwrap_or(Connected::Failed("failed")), window, cx);
            });
        }));
    }

    pub(super) fn stop_connecting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Connecting { job, dialog } = std::mem::take(&mut self.connecting);
        if let Some(dialog) = dialog {
            window.close_dialog_by_id(dialog, cx);
        }
        // The last thing, because it may be the one that is running.
        drop(job);
    }

    fn server_answered(
        &mut self,
        name: String,
        then: Arrive,
        answer: Connected,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.weak_entity();
        match answer {
            Connected::To(folder) => {
                self.try_again_on(&name, window, cx);
                match then {
                    Arrive::Here => self.go_to(Step::To(Place::Folder(folder)), window, cx),
                    Arrive::InNewTab => self.open_behind(Place::Folder(folder), cx),
                    Arrive::At(folder) => self.go_to(Step::To(Place::Folder(folder)), window, cx),
                }
                self.focus_pane(window, cx);
                cx.notify();
            }
            Connected::NeedsPassword { was_wrong } => ask::password(this, name, then, was_wrong, window, cx),
            Connected::Identity { shown, is_changed } => {
                ask::identity(this, name, then, shown, is_changed, window, cx);
            }
            Connected::Failed("cancelled") => {}
            Connected::Failed(code) => ask::problem(this, name, then, code, window, cx),
        }
    }

    /// Folders of this server that could not be shown before the user signed in.
    fn try_again_on(&self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let is_on = |place: &Place| matches!(place, Place::Folder(folder) if split_remote(folder).is_some_and(|(server, _)| server == name));
        for (key, pane) in &self.panes {
            if self.place_of(*key).is_some_and(is_on)
                && let Some(folder) = pane.shown_folder().cloned()
            {
                folder.update(cx, |folder, cx| folder.try_again(window, cx));
            }
        }
    }
}
