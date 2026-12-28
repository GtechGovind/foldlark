//! The app's icon on the taskbar: pins and recent folders on its right click, and the progress of file work.

use std::path::{Path, PathBuf};

use backend_core::settings::Settings;
use backend_engine::{
    instance::DATA,
    taskbar::{JumpList, Taskbar, TaskbarProgress},
};
use gpui::{App, Global, Task};

use super::{Backend, NAME, change_settings, portable::is_portable};
use crate::{transfers, ui::text::t};

struct Icon {
    taskbar: Taskbar,
    progress: TaskbarProgress,
    list: Option<JumpList>,
    /// A copy with other data must not replace the list of the user. A private or portable one must not add to it.
    has_list: bool,
    _follow: [Task<()>; 2],
}

impl Global for Icon {}

/// Until the app ends. Without a thread the icon stays plain.
pub fn start(cx: &mut App) {
    let engine = Backend::engine(cx);
    let (home, is_private) = (engine.home, engine.is_private);
    let pins = home.watch_pins();
    let Ok((taskbar, removed)) = Taskbar::start(NAME, home) else { return };
    let follow_pins = cx.spawn(async move |cx| {
        while pins.recv().await.is_ok() {
            cx.update(folders_changed);
        }
    });
    let follow_removed = cx.spawn(async move |cx| {
        while let Some(folders) = removed.next().await {
            cx.update(|cx| change_settings(move |settings| keep_off(settings, &folders), cx));
        }
    });
    let has_list = std::env::var_os(DATA).is_none() && !is_private && !is_portable(cx);
    let icon =
        Icon { taskbar, progress: TaskbarProgress::None, list: None, has_list, _follow: [follow_pins, follow_removed] };
    cx.set_global(icon);
}

/// Remembers that the user opened a folder.
pub fn opened(folder: &Path, cx: &mut App) {
    Backend::engine(cx).home.opened(folder, true);
    folders_changed(cx);
}

fn folders_changed(cx: &mut App) {
    if cx.try_global::<Icon>().is_some_and(|icon| icon.has_list) {
        let list = Backend::engine(cx).settings.read(list_for);
        let icon = cx.global_mut::<Icon>();
        icon.taskbar.list(list.clone());
        icon.list = Some(list);
    }
}

/// Makes the list again when a setting changed what belongs on it.
pub fn settings_changed(cx: &mut App) {
    let Some(shown) = cx.try_global::<Icon>().and_then(|icon| icon.list.clone()) else { return };
    if Backend::engine(cx).settings.read(list_for) != shown {
        folders_changed(cx);
    }
}

/// Shows how far all file work is. Nothing happens when the icon shows that already.
pub fn work_changed(cx: &mut App) {
    let progress = transfers::progress(cx);
    if cx.try_global::<Icon>().is_some_and(|icon| icon.progress != progress) {
        let icon = cx.global_mut::<Icon>();
        icon.progress = progress;
        icon.taskbar.show(progress);
    }
}

fn list_for(settings: &Settings) -> JumpList {
    JumpList {
        pinned: t("window.taskbar.pinned").into(),
        recent: t("window.taskbar.recent").into(),
        // Who wants no recent files on Home does not want them on the taskbar either.
        has_recent: settings.home_recent,
        without: settings.not_on_taskbar.iter().map(PathBuf::from).collect(),
    }
}

fn keep_off(settings: &mut Settings, folders: &[PathBuf]) {
    for folder in folders {
        let folder = folder.to_string_lossy().into_owned();
        if !settings.not_on_taskbar.contains(&folder) {
            settings.not_on_taskbar.push(folder);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/app/taskbar.rs"]
mod tests;
