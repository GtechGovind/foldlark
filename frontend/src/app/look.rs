//! Makes the settings visible: colours, glass and motion, in every window.

use backend_core::{
    logs::{Job, events},
    settings::{Motion, Settings, Touch},
};
use gpui::App;

use super::{Backend, dialogs, own_theme, rules::follow_rules, summon, taskbar};
use crate::{
    ui::{
        keys, language, motion,
        theme::{self, WindowsEase},
        touch,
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
    match settings.touch {
        Touch::Automatic => {}
        now => set_touch_mode(now == Touch::On, cx),
    }
    theme::apply(&settings, cx);
}

/// Makes everything large enough for fingers, or as it was.
pub fn set_touch_mode(is_on: bool, cx: &mut App) {
    if touch::is_on() == is_on {
        return;
    }
    let job = Job::start(events::TOUCH_MODE);
    touch::set(is_on);
    // Later, because the window that asks is busy with this right now.
    cx.defer(move |cx| {
        apply_look(cx);
        window::settings_changed(cx);
        job.done(Some(u64::from(is_on)));
    });
}

/// Shows changed settings everywhere, whoever changed them. All that depends on a setting is here.
pub fn follow_changes(cx: &mut App) {
    apply_look(cx);
    window::settings_changed(cx);
    taskbar::settings_changed(cx);
    follow_rules(cx);
    summon::follow(cx);
    dialogs::follow(cx);
}

/// Changes a setting, shows it in every window and saves it. The window does not wait for the disk.
pub fn change_settings(change: impl FnOnce(&mut Settings), cx: &mut App) {
    let saved = Backend::engine(cx).settings.change_later(change);
    // Later, because the window that asks is busy with this right now.
    cx.defer(follow_changes);
    let Ok(saved) = saved else { return window::tell("window.busy", cx) };
    cx.spawn(async move |cx| {
        if let Some(code) = saved.next().await {
            cx.update(|cx| window::tell(window::settings_problem(code), cx));
        }
    })
    .detach();
}
