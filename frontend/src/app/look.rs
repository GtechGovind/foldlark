//! Makes the settings visible: colours, glass and motion, in every window.

use backend_core::settings::{Motion, Settings};
use gpui::App;

use super::{Backend, dialogs, own_theme, summon, taskbar};
use crate::{
    ui::{
        keys, language, motion,
        theme::{self, WindowsEase},
    },
    window,
};

/// Call it at the start and after each change of the settings or of Windows' own theme.
pub fn apply_look(cx: &mut App) {
    let file = Backend::engine(cx).settings.read(|settings| settings.theme_file.clone());
    own_theme::follow(&file, cx);
    show_look(cx);
}

pub(super) fn show_look(cx: &mut App) {
    let settings = Backend::engine(cx).settings.read(Settings::clone);
    language::set(settings.language, cx);
    let has_animations = cx.try_global::<WindowsEase>().is_none_or(|ease| ease.0.has_animations);
    cx.set_reduce_motion(settings.motion == Motion::Off || !has_animations);
    keys::set(&settings, cx);
    motion::set(&settings, cx);
    theme::apply(&settings, cx);
}

/// Shows changed settings in every window.
pub fn settings_changed(cx: &mut App) {
    apply_look(cx);
    window::settings_changed(cx);
    taskbar::settings_changed(cx);
    summon::follow(cx);
    dialogs::follow(cx);
}

/// Changes a setting, shows it in every window and saves it. The window does not wait for the disk.
pub fn change_settings(change: impl FnOnce(&mut Settings), cx: &mut App) {
    let saved = Backend::engine(cx).settings.change_later(change);
    // Later, because the window that asks is busy with this right now.
    cx.defer(settings_changed);
    let Ok(saved) = saved else { return window::tell("window.busy", cx) };
    cx.spawn(async move |cx| {
        if let Some(code) = saved.next().await {
            cx.update(|cx| window::tell(window::settings_problem(code), cx));
        }
    })
    .detach();
}
