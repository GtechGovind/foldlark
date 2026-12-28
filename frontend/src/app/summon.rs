//! The keys that show or hide the app from everywhere, also while no window is open.

use backend_core::settings::SummonKeys;
use backend_engine::hotkey::{self, HotkeyNews};
use gpui::{App, Global, Task};

use super::{Backend, background, start};
use crate::window;

#[derive(Default)]
struct Summon {
    keys: SummonKeys,
    /// Dropping it gives the keys back.
    job: Option<Task<()>>,
    taken: Taken,
}

/// Whether another app holds the keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Taken {
    #[default]
    No,
    /// The user has not heard of it, because there was no window.
    Untold,
    Told,
}

impl Global for Summon {}

/// Holds the keys of the settings. Call it whenever they may have changed. Only the copy that later starts
/// reach does this, because two copies would answer the same keys.
pub fn follow(cx: &mut App) {
    let wanted = Backend::engine(cx).settings.read(|settings| settings.summon);
    let keys = if background::is_reachable(cx) { wanted } else { SummonKeys::Off };
    let summon = cx.default_global::<Summon>();
    if summon.keys == keys {
        return;
    }
    // The keys of before are given back first.
    *summon = Summon { keys, ..Summon::default() };
    let job = match hotkey::follow(keys) {
        Ok(Some(job)) => job,
        Ok(None) => return,
        Err(_) => return set_taken(cx),
    };
    let job = cx.spawn(async move |cx| {
        while let Some(news) = job.next().await {
            cx.update(|cx| match news {
                HotkeyNews::Ready => {}
                HotkeyNews::Taken => set_taken(cx),
                HotkeyNews::OpenOn(screen) => start::open_window_on(screen, cx),
            });
        }
    });
    cx.default_global::<Summon>().job = Some(job);
}

/// Whether another app holds the keys, so that they do nothing.
pub fn is_taken(cx: &App) -> bool {
    cx.try_global::<Summon>().is_some_and(|summon| summon.taken != Taken::No)
}

/// Tells the user, once a window can say it.
pub fn say_if_taken(cx: &mut App) {
    if !cx.windows().is_empty() && cx.default_global::<Summon>().taken == Taken::Untold {
        cx.default_global::<Summon>().taken = Taken::Told;
        window::tell("settings.summon.taken", cx);
    }
}

fn set_taken(cx: &mut App) {
    cx.default_global::<Summon>().taken = Taken::Untold;
    say_if_taken(cx);
    // The settings show it too.
    cx.refresh_windows();
}

#[cfg(test)]
#[path = "../../tests/unit/app/summon.rs"]
mod tests;
