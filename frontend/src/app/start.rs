//! The order in which the app starts, and what waits until the first frame is on screen.

use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, sync_channel},
    thread,
    time::Duration,
};

use backend_core::{
    actions::{Action, action_named},
    logs::{self, Job, events},
    navigation::Place,
};
use backend_engine::{
    Running, diagnostics, ease, explorer,
    hotkey::Screen,
    instance::{self, Ask, Listener, Request},
    private,
    settings::SettingsNews,
};
use gpui::{App, AppContext, Global, Task};

use super::{Backend, background, dialogs, summon, taskbar, updates};
use crate::{settings, sharing, transfers, ui::theme::WindowsEase, window};

/// The window waits no longer than this for the log file. The app also works without logs.
const LOG_LIMIT: Duration = Duration::from_millis(50);

/// What hears of later starts of the app, until it is put to work after the first frame.
pub struct LaterStarts(pub Option<Listener>);

impl Global for LaterStarts {}

/// The last run ended with a crash, and the user does not know that there is a report.
struct Crashed;

impl Global for Crashed {}

/// Set once [`start_work`] ran.
struct Working {
    /// Why the settings could not be read, until a window can say it.
    problem: Option<&'static str>,
}

impl Global for Working {}

/// Starts logging away from the window's thread, and then the job that ends with the first frame.
pub fn start_logs(folder: PathBuf) -> Receiver<(Job, bool)> {
    let (sender, start) = sync_channel(1);
    // Without a thread the app runs without logs.
    let _ = thread::Builder::new().name("start logs".into()).spawn(move || {
        let _ = logs::start_logging(&folder, "app");
        let has_crashed = diagnostics::watch_crashes(&folder);
        // The window may have stopped waiting.
        let _ = sender.send((Job::start(events::APP), has_crashed));
    });
    start
}

/// The job from [`start_logs`], or a new one when the disk is slow.
pub fn start_job(start: &Receiver<(Job, bool)>, cx: &mut App) -> Job {
    let Ok((job, has_crashed)) = start.recv_timeout(LOG_LIMIT) else { return Job::start(events::APP) };
    if has_crashed {
        cx.set_global(Crashed);
    }
    job
}

/// Everything that could make the first frame late. Called once a window is on screen.
pub fn after_first_frame(cx: &mut App) {
    if cx.has_global::<LaterStarts>() {
        start_work(cx);
    }
    // Tests have nothing to start.
    if !cx.has_global::<Working>() {
        return;
    }
    background::follow(cx);
    sharing::follow(cx);
    if let Some(code) = std::mem::take(&mut cx.global_mut::<Working>().problem) {
        window::tell(window::settings_problem(code), cx);
    }
    if cx.has_global::<Crashed>() {
        cx.remove_global::<Crashed>();
        window::tell("window.crashed", cx);
    }
    summon::say_if_taken(cx);
    updates::window_opened(cx);
    settings::show_first_run(cx);
}

/// What the app does besides drawing: the index, and listening for later starts. Done once.
pub fn start_work(cx: &mut App) {
    let listener = cx.remove_global::<LaterStarts>().0;
    let engine = Backend::engine(cx);
    cx.set_global(Working { problem: engine.settings.problem() });
    engine.search.start(&engine.settings);
    taskbar::start(cx);
    follow_windows(cx);
    // A copy for a test or a private one must not replace the program of the user.
    if std::env::var_os(instance::DATA).is_none() && !engine.is_private {
        explorer::refresh_program();
    }
    // Another thread deletes, and without one the next start does.
    cx.background_spawn(async { private::clean_up(&std::env::temp_dir()) }).detach();
    if let Some(listener) = listener {
        follow_later_starts(listener, cx);
    }
    logs::note(events::APP_READY);
}

/// Until the task is dropped.
pub fn follow_settings(cx: &mut App) -> Task<()> {
    // Without a thread the settings are read at the next start.
    let Ok(news) = Backend::engine(cx).settings.watch() else { return Task::ready(()) };
    cx.spawn(async move |cx| {
        while let Some(news) = news.next().await {
            cx.update(|cx| match news {
                SettingsNews::Changed => super::settings_changed(cx),
                SettingsNews::NotUsed(_) => window::tell("window.settings.edit_not_used", cx),
                SettingsNews::KeptCopy => window::tell("settings.share.kept_copy", cx),
                SettingsNews::DatabaseReplaced => window::tell("window.database_replaced", cx),
            });
        }
    })
}

/// Contrast colours, text size and movement change while the app runs.
fn follow_windows(cx: &mut App) {
    // Without a thread the app follows at its next start.
    let Ok(changes) = ease::watch() else { return };
    cx.spawn(async move |cx| {
        while let Some(now) = changes.next().await {
            cx.update(|cx| {
                cx.set_global(WindowsEase(now));
                super::settings_changed(cx);
            });
        }
    })
    .detach();
}

fn follow_later_starts(listener: Listener, cx: &mut App) {
    let listen = Running::start("later starts", |events, _| {
        // Only the end of the process lets the newer program start, so that all data is saved by then.
        std::mem::forget(listener.run(&mut |request| events.send(request)));
    });
    // Without a thread, a later start opens its own window after a second.
    let Ok(requests) = listen else { return };
    background::set_reachable(true, cx);
    summon::follow(cx);
    dialogs::follow(cx);
    cx.spawn(async move |cx| {
        while let Some(request) = requests.next().await {
            cx.update(|cx| started_again(request, cx));
        }
        cx.update(|cx| {
            background::set_reachable(false, cx);
            summon::follow(cx);
            dialogs::follow(cx);
        });
    })
    .detach();
}

/// Answers first: opening a window can take longer than the other copy waits.
fn started_again(request: Request, cx: &mut App) {
    if request.newer && cx.windows().is_empty() && !transfers::is_working(cx) && !sharing::is_working(cx) {
        request.leave();
        return cx.quit();
    }
    if let Ask::Run { action, on } = &request.ask {
        return run_action(&request, action_named(action), on.as_deref(), cx);
    }
    // One that waits no longer opens its own window, but a second one does no harm.
    request.accept();
    if request.ask != Ask::Ready {
        open_window(request.ask, Job::start(events::APP), cx);
    }
}

/// Does what the action does in the window used last, or says why it cannot.
fn run_action(request: &Request, action: Option<&'static Action>, on: Option<&Path>, cx: &mut App) {
    let checked = action.ok_or("unknown_action").and_then(|action| {
        window::can_run_from_outside(action.id, on, cx)?;
        Ok(action.id)
    });
    match checked {
        // Never after the other side gave up: it says then that nothing was done.
        Ok(action) => {
            if request.accept() {
                window::run_from_outside(action, cx);
            }
        }
        Err(code) => request.refuse(code),
    }
}

/// A folder opens in the window used last, unless the user or the one who asks wants another place.
/// Without a folder, as from the Start menu, a new window opens.
pub fn open_window(ask: Ask, job: Job, cx: &mut App) {
    background::wake(cx);
    let (path, select, place) = match ask {
        Ask::Window | Ask::Ready | Ask::Run { .. } => return window::open(window::start_place(cx), job, cx),
        Ask::Import => return window::go_from_outside(Place::Import, job, cx),
        Ask::Folder(folder) => (folder, false, None),
        Ask::Select(item) => (item, true, None),
        Ask::OpenIn { path, select, place } => (path, select, Some(place)),
    };
    let folder = if select { path.parent().unwrap_or(&path).to_owned() } else { path.clone() };
    // Nobody named a file yet. A copy for a test must not get on Windows' list of open folders.
    if !select && place.is_none() && std::env::var_os(instance::DATA).is_none() {
        select_later(folder.clone(), cx);
    }
    window::open_from_outside(folder, select.then_some(path), place, job, cx);
    cx.activate(true);
}

/// Opens the first window on this screen, after the keys for it were pressed.
pub fn open_window_on(screen: Screen, cx: &mut App) {
    background::wake(cx);
    window::open_on(screen, cx);
    cx.activate(true);
}

/// Windows says only after the folder is open which file "Show in folder" of another program means.
fn select_later(folder: PathBuf, cx: &App) {
    // Without a thread the folder opens without a selected file.
    let Ok(selection) = explorer::selection_in(folder) else { return };
    cx.spawn(async move |cx| {
        if let Some(item) = selection.next().await {
            cx.update(|cx| {
                window::select_from_outside(&item, cx);
                cx.activate(true);
            });
        }
    })
    .detach();
}
