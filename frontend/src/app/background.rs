//! Stays ready without a window, so that the next one opens at once.
//!
//! Without a window nothing may run by itself: GPUI's frame clock is stopped, the settings file is not
//! looked at, and Windows gets the memory back.

use std::time::Duration;

use backend_core::logs::{self, events};
use backend_engine::explorer::trim_memory;
use gpui::{App, AppContext, Global, GraphicalEnvironment, Task, WindowingRequest};

use super::{
    Backend,
    quit::{is_working, quit_if_idle},
    start::follow_settings,
};
use crate::{sharing, transfers};

/// People often open the next window soon after closing one. That one needs no new start of the graphics.
const REST_AFTER: Duration = Duration::from_secs(5);
/// When Windows gets the memory back. More than once, because the index may still read the drives after
/// the first time. Then it stays quiet: each time wakes the app.
const TRIM_AFTER: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(60), Duration::from_secs(300)];

#[derive(Default)]
struct Background {
    /// Later starts can reach this copy. If not, a copy without a window would be lost.
    reachable: bool,
    settings: Option<Task<()>>,
    /// Goes to rest, unless a window opens first.
    rest: Option<Task<()>>,
}

impl Global for Background {}

/// Whether later starts reach this copy, so that it is the one for the whole PC.
pub fn is_reachable(cx: &App) -> bool {
    cx.try_global::<Background>().is_some_and(|background| background.reachable)
}

pub fn set_reachable(reachable: bool, cx: &mut App) {
    cx.default_global::<Background>().reachable = reachable;
    if !reachable && cx.windows().is_empty() {
        window_closed(cx);
    }
}

/// Call it before a window opens, and once the first one shows.
pub fn wake(cx: &mut App) {
    cx.default_global::<Background>().rest = None;
    if cx.graphical_environment().is_none() {
        // On Windows this is done at once. When it fails, opening the window fails and says so.
        cx.request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect())).detach();
    }
}

/// Follows edits of the settings file while there is a window that shows them.
pub fn follow(cx: &mut App) {
    if cx.default_global::<Background>().settings.is_none() {
        let following = follow_settings(cx);
        cx.default_global::<Background>().settings = Some(following);
    }
}

/// Stays ready after the last window, or ends the app when the user does not want that. Copies, moves and
/// deletes are finished first.
pub fn window_closed(cx: &mut App) {
    let reachable = cx.default_global::<Background>().reachable;
    let shares = sharing::window_closed(cx);
    let works = transfers::window_closed(reachable, cx) || shares;
    if !cx.windows().is_empty() {
        return;
    }
    // Without a window, nobody would know why the USB stick with the program cannot be taken out.
    let stays = Backend::engine(cx).settings.read(|settings| settings.keep_running) && !super::is_portable(cx);
    if works || stays && reachable || !quit_if_idle(cx) {
        rest(cx);
    }
}

/// Lets go of everything that only a window needs.
pub fn rest(cx: &mut App) {
    let task = cx.spawn(async move |cx| {
        cx.background_executor().timer(REST_AFTER).await;
        cx.update(|cx| {
            if cx.graphical_environment().is_some() {
                cx.request_windowing(WindowingRequest::Headless).detach();
            }
        });
        logs::note(events::APP_BACKGROUND);
        // Files of a locked archive may still be on their way to another folder.
        while cx.update(|cx| is_working(cx)) {
            cx.background_executor().timer(REST_AFTER).await;
        }
        let engine = cx.update(|cx| Backend::engine(cx));
        cx.background_spawn(async move { engine.lock_archives() }).await;
        for wait in TRIM_AFTER {
            cx.background_executor().timer(wait).await;
            cx.background_spawn(async { trim_memory() }).await;
        }
    });
    let background = cx.default_global::<Background>();
    background.settings = None;
    background.rest = Some(task);
}

#[cfg(test)]
#[path = "../../tests/unit/app/background.rs"]
mod tests;
