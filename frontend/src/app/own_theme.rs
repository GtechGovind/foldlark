//! Keeps the user's own theme in step with its file.

use backend_core::settings::ThemeFile;
use gpui::{App, Global, Task};

use super::{Backend, look::show_look};
use crate::{
    ui::{
        theme,
        theme_file::{OwnTheme, is_readable},
    },
    window,
};

/// The name of the file that is followed. Empty when the app has its own colours.
struct Following {
    file: String,
    _task: Option<Task<()>>,
}

impl Global for Following {}

/// Call it at the start and after each change of the settings.
pub fn follow(file: &str, cx: &mut App) {
    let now = cx.try_global::<Following>().map_or("", |following| &following.file);
    if now == file {
        return;
    }
    cx.set_global(OwnTheme::default());
    let news = (!file.is_empty()).then(|| Backend::engine(cx).themes.follow(file.into()));
    let task = match news {
        Some(Ok(news)) => Some(cx.spawn(async move |cx| {
            while let Some(news) = news.next().await {
                cx.update(|cx| take(news, cx));
            }
        })),
        Some(Err(_)) => {
            cx.set_global(OwnTheme { file: None, problem: Some("settings.own_theme.gone") });
            None
        }
        None => None,
    };
    cx.set_global(Following { file: file.into(), _task: task });
}

fn take(news: Result<ThemeFile, &'static str>, cx: &mut App) {
    let before = cx.remove_global::<OwnTheme>();
    let own = match news {
        Ok(file) if is_readable(&file, theme::ours(file.dark)) => OwnTheme { file: Some(file), problem: None },
        Ok(_) => OwnTheme { problem: Some("settings.own_theme.unreadable"), ..before },
        // Also while an editor puts a new file in place of the old one, and on another PC with the same settings.
        Err("not_found") => OwnTheme { problem: Some("settings.own_theme.gone"), ..before },
        Err("theme_bad_color") => OwnTheme { problem: Some("settings.own_theme.bad_color"), ..before },
        Err(_) => OwnTheme { problem: Some("settings.own_theme.broken"), ..before },
    };
    let problem = own.problem.filter(|_| own.file.is_some());
    cx.set_global(own);
    show_look(cx);
    // Only while the user edits. Without a theme in use, the settings page says what is wrong.
    if let Some(problem) = problem {
        window::tell(problem, cx);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/app/own_theme.rs"]
mod tests;
