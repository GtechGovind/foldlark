//! Newer versions of the app: looks for them, fetches them and starts their setup, for all windows together.
//!
//! Nothing here happens by itself, except one look a day when the user turned that on.

use backend_engine::{
    Running,
    updates::{Update, UpdateNews, UpdateState},
};
use gpui::{App, Global, Task};

use super::{
    Backend,
    quit::{is_working, stop_and_quit},
};
use crate::window;

/// How far it is. The settings show it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateStep {
    /// Nobody asked yet.
    #[default]
    Quiet,
    Looking,
    /// This is the newest version.
    Newest,
    /// Its state says what the user can do with it.
    Known(Update),
    /// So many bytes are here.
    Fetching(Update, u64),
    /// Its setup starts as soon as no file is being copied.
    Waiting(Update),
    /// With a short reason. The version is there when it can be tried again.
    Failed(&'static str, Option<Update>),
}

#[derive(Default)]
struct Updates {
    step: UpdateStep,
    /// Dropping it stops the work.
    job: Option<Task<()>>,
    /// What an earlier run of the app left was looked at.
    has_started: bool,
}

impl Global for Updates {}

pub fn step(cx: &App) -> UpdateStep {
    cx.try_global::<Updates>().map(|updates| updates.step.clone()).unwrap_or_default()
}

/// Once a window shows. Says when an update did not install, and looks for a new one if it is time.
pub fn window_opened(cx: &mut App) {
    let engine = Backend::engine(cx);
    // A private copy asks nobody anything.
    if engine.is_private || !engine.updates.are_possible() {
        return;
    }
    if !std::mem::replace(&mut cx.default_global::<Updates>().has_started, true) {
        // Without a thread, the same happens at the next start.
        let Ok(started) = engine.updates.after_start() else { return };
        cx.spawn(async move |cx| {
            let not_installed = started.next().await.flatten();
            cx.update(|cx| {
                if not_installed.is_some() {
                    window::tell("updates.not_installed", cx);
                }
                show_known(cx);
                look_if_wanted(cx);
            });
        })
        .detach();
    } else {
        look_if_wanted(cx);
    }
}

/// What was found the last time, so that the settings show it at once.
fn show_known(cx: &mut App) {
    let Ok(known) = Backend::engine(cx).updates.known() else { return };
    cx.spawn(async move |cx| {
        let known = known.next().await.flatten();
        cx.update(|cx| {
            if let (Some(update), UpdateStep::Quiet) = (known, step(cx)) {
                set(UpdateStep::Known(update), cx);
            }
        });
    })
    .detach();
}

/// One look a day, if the user wants that. Trouble is not worth a message then.
fn look_if_wanted(cx: &mut App) {
    let engine = Backend::engine(cx);
    if !engine.settings.read(|settings| settings.look_for_updates) || cx.default_global::<Updates>().job.is_some() {
        return;
    }
    let Ok(looked) = engine.updates.look_again() else { return };
    let before = step(cx);
    cx.spawn(async move |cx| {
        let Some(Ok(Some(update))) = looked.next().await else { return };
        cx.update(|cx| {
            // The user may be ahead of us.
            if step(cx) == before {
                set(UpdateStep::Known(update), cx);
                window::tell("updates.found_one", cx);
            }
        });
    })
    .detach();
}

pub fn look(cx: &mut App) {
    let Ok(looked) = Backend::engine(cx).updates.look() else { return fail("failed", None, cx) };
    set(UpdateStep::Looking, cx);
    let job = cx.spawn(async move |cx| {
        let looked = looked.next().await.unwrap_or(Err("failed"));
        cx.update(|cx| match looked {
            Ok(Some(update)) => finish(UpdateStep::Known(update), cx),
            Ok(None) => finish(UpdateStep::Newest, cx),
            Err(code) => fail(code, None, cx),
        });
    });
    cx.default_global::<Updates>().job = Some(job);
}

pub fn fetch(update: Update, cx: &mut App) {
    match Backend::engine(cx).updates.fetch() {
        Ok(news) => {
            set(UpdateStep::Fetching(update.clone(), 0), cx);
            follow(news, update, cx);
        }
        Err(_) => fail("failed", Some(update), cx),
    }
}

/// Stops a look, a download or a wait. What was found stays known.
pub fn stop(cx: &mut App) {
    let known = match step(cx) {
        UpdateStep::Fetching(update, _) | UpdateStep::Waiting(update) => UpdateStep::Known(update),
        _ => UpdateStep::Quiet,
    };
    finish(known, cx);
}

/// Starts the setup and ends the app. It never stops work with files: then it only says so.
pub fn install(update: Update, cx: &mut App) {
    if is_working(cx) {
        return window::tell("updates.files_first", cx);
    }
    let engine = Backend::engine(cx);
    match engine.updates.install(&engine.operations) {
        Ok(news) => {
            set(UpdateStep::Waiting(update.clone()), cx);
            follow(news, update, cx);
        }
        Err(_) => fail("failed", Some(update), cx),
    }
}

fn follow(news: Running<UpdateNews>, update: Update, cx: &mut App) {
    let job = cx.spawn(async move |cx| {
        while let Some(news) = news.next().await {
            cx.update(|cx| match news {
                UpdateNews::Fetched(done) => set(UpdateStep::Fetching(update.clone(), done), cx),
                UpdateNews::WaitsForFiles => {}
                UpdateNews::Failed(code) => fail(code, Some(update.clone()), cx),
                // The setup runs and waits for our end. What was started since then has not begun.
                UpdateNews::Done if matches!(step(cx), UpdateStep::Waiting(_)) => stop_and_quit(cx),
                UpdateNews::Done => {
                    finish(UpdateStep::Known(Update { state: UpdateState::Fetched, ..update.clone() }), cx);
                }
            });
        }
    });
    cx.default_global::<Updates>().job = Some(job);
}

fn fail(code: &'static str, update: Option<Update>, cx: &mut App) {
    // One that is not here or not right has to be fetched again.
    let update = update.map(|update| Update { state: UpdateState::Found, ..update });
    finish(UpdateStep::Failed(code, update), cx);
}

fn finish(step: UpdateStep, cx: &mut App) {
    cx.default_global::<Updates>().job = None;
    set(step, cx);
}

fn set(step: UpdateStep, cx: &mut App) {
    cx.default_global::<Updates>().step = step;
    // The settings may be open in any of them.
    cx.refresh_windows();
}

#[cfg(test)]
#[path = "../../tests/unit/app/updates.rs"]
pub(crate) mod tests;
