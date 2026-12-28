//! Ejects a drive and says how it went.

use backend_core::items::ItemPath;
use backend_engine::eject::{EjectError, Ejecting};
use gpui::{Context, Window};

use super::{MainWindow, words::folder_name};
use crate::{
    app::Backend,
    ui::text::{t, t_with},
};

/// All of its messages share this, so the last one is the only one on screen.
const MESSAGE: &str = "window.eject.done";
/// More programs than this only fill the screen.
const MOST_NAMES: usize = 4;

impl MainWindow {
    pub(super) fn eject(&mut self, root: ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        let name = folder_name(&root, &self.sidebar.drives);
        let Ok(running) = Backend::engine(cx).eject(root) else { return self.tell("window.busy", window, cx) };
        // It goes on when this page changes. A closed window ends the wait for a copy, and the drive stays.
        cx.spawn_in(window, async move |this, cx| {
            while let Some(news) = running.next().await {
                let text = said(&news, &name);
                if this.update_in(cx, |this, window, cx| this.say(MESSAGE, text, window, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
    }
}

fn said(news: &Ejecting, name: &str) -> String {
    let key = match news {
        Ejecting::WaitsForWork => "window.eject.waits",
        Ejecting::Done => "window.eject.done",
        Ejecting::Failed(EjectError::InUse(who)) if !who.is_empty() => {
            let mut names = who.iter().take(MOST_NAMES).cloned().collect::<Vec<_>>().join(", ");
            if who.len() > MOST_NAMES {
                names.push('…');
            }
            return t("window.eject.used_by").replacen("{name}", name, 1).replacen("{who}", &names, 1);
        }
        Ejecting::Failed(error) => match error {
            EjectError::InUse(_) => "window.eject.in_use",
            EjectError::BuiltIn => "window.eject.built_in",
            EjectError::AccessDenied => "window.eject.denied",
            EjectError::Gone => "window.eject.gone",
            EjectError::Other => "window.eject.failed",
        },
    };
    t_with(key, name)
}

#[cfg(test)]
#[path = "../../tests/unit/window/ejecting.rs"]
mod tests;
