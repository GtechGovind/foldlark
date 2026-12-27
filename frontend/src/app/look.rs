//! Makes the settings visible: colours, glass and motion, in every window.

use backend_core::settings::{Motion, Settings};
use backend_engine::instance;
use gpui::App;

use super::Backend;
use crate::{ui::theme, window};

/// Call it at the start and after each change of the settings or of Windows' own theme.
pub fn apply_look(cx: &mut App) {
    let (theme, glass, motion) =
        Backend::engine(cx).settings.read(|settings| (settings.theme, settings.glass, settings.motion));
    cx.set_reduce_motion(motion == Motion::Off || !instance::has_animations());
    theme::set_glass(glass, cx);
    theme::apply(theme, cx);
}

/// Changes a setting, shows it in every window and saves it. The window does not wait for the disk.
pub fn change_settings(change: impl FnOnce(&mut Settings) + Send + 'static, cx: &mut App) {
    let saved = Backend::engine(cx).settings.change_later(change);
    let Ok(saved) = saved else { return window::tell("window.busy", cx) };
    cx.spawn(async move |cx| {
        let problem = saved.next().await;
        cx.update(|cx| {
            apply_look(cx);
            window::settings_changed(cx);
            if let Some(code) = problem {
                window::tell(window::settings_problem(code), cx);
            }
        });
    })
    .detach();
}
