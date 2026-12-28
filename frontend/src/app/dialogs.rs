//! Keeps the helper for other programs' Open and Save windows running while the user wants it.

use backend_engine::dialogs::DialogWords;
use gpui::{App, Global, Task};

use super::{Backend, background};
use crate::{ui::text::t, window};

#[derive(Default)]
struct Dialogs {
    is_wanted: bool,
    /// Dropping it ends the helper.
    job: Option<Task<()>>,
}

impl Global for Dialogs {}

/// Follows the setting. Call it whenever that may have changed. Only the copy that later starts reach does this,
/// because two would show two buttons.
pub fn follow(cx: &mut App) {
    let engine = Backend::engine(cx);
    let is_wanted = background::is_reachable(cx) && engine.settings.read(|settings| settings.dialog_folders);
    let dialogs = cx.default_global::<Dialogs>();
    if dialogs.is_wanted == is_wanted {
        return;
    }
    *dialogs = Dialogs { is_wanted, job: None };
    if !is_wanted {
        return;
    }
    let words = DialogWords { button: t("dialogs.button").into(), empty: t("dialogs.empty").into() };
    let Ok(watching) = engine.dialogs.follow(words) else { return window::tell("dialogs.failed", cx) };
    let job = cx.spawn(async move |cx| {
        // It ends only when something is wrong.
        if watching.next().await.is_some() {
            cx.update(|cx| window::tell("dialogs.failed", cx));
        }
    });
    cx.default_global::<Dialogs>().job = Some(job);
}

#[cfg(test)]
#[path = "../../tests/unit/app/dialogs.rs"]
mod tests;
