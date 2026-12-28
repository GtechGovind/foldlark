//! The order in which the app starts, and what waits until the first frame is on screen.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::AtomicBool,
        mpsc::{Receiver, sync_channel},
    },
    thread,
    time::Duration,
};

use backend_core::{
    actions::{Action, action_named},
    logs::{self, Job, events},
    navigation::{Place, Tool},
    settings::Trouble,
};
use backend_engine::{
    Running, diagnostics, ease, explorer,
    hotkey::Screen,
    instance::{self, Ask, Listener, Request},
    places::known,
    private,
    settings::SettingsNews,
};
use gpui::{App, AppContext, Global, Task};

use super::{
    Backend, background, dialogs,
    quit::{is_working, quit_if_idle},
    summon, taskbar, updates,
};
use crate::{
    settings, sharing,
    ui::{text::t_with, theme::WindowsEase},
    window,
};

/// The window waits no longer than this for the log file. The app also works without logs.
const LOG_LIMIT: Duration = Duration::from_millis(50);

/// What hears of later starts of the app.
pub struct LaterStarts {
    requests: Running<Request>,
    /// Set when the app ends.
    pub is_ending: Arc<AtomicBool>,
}

/// Keeps it until the first frame. Whoever starts the app before that has its answer, and what it asked waits here.
pub struct Waiting(pub Option<LaterStarts>);

impl Global for Waiting {}

/// Answers later starts from now on. Without a thread, `None`: nobody can reach this copy.
pub fn listen(listener: Listener) -> Option<LaterStarts> {
    let is_ending = listener.ending();
    let requests = Running::start("later starts", |events, _| {
        // Only the end of the process lets the newer program start, so that all data is saved by then.
        std::mem::forget(listener.run(&mut |request| events.send(request)));
    });
    Some(LaterStarts { requests: requests.ok()?, is_ending })
}

/// The last run ended with a crash, and the user does not know that there is a report.
struct Crashed;

impl Global for Crashed {}

/// Set once [`start_work`] ran.
struct Working {
    /// Why the settings could not be read, until a window can say it.
    problem: Option<&'static str>,
    /// Until a window can ask about a takeover that is not whole.
    checks_takeover: bool,
}

impl Global for Working {}

/// The job that lasts as long as the app.
struct Life(Job);

impl Global for Life {}

/// Starts logging away from the window's thread, and then the job that lasts as long as the app.
/// Also says whether the last run ended with a crash.
pub fn start_logs(folder: PathBuf) -> Receiver<(Job, bool)> {
    let (sender, start) = sync_channel(1);
    // Without a thread the app runs without logs.
    let _ = thread::Builder::new().name("start logs".into()).spawn(move || {
        let _ = logs::start_logging(&folder, "app");
        let job = Job::start(events::APP);
        logs::note(events::APP_LOG_READY);
        let has_crashed = diagnostics::watch_crashes(&folder);
        // The window may have stopped waiting.
        let _ = sender.send((job, has_crashed));
    });
    start
}

/// Keeps the job from [`start_logs`], or a new one when the disk is slow, until [`life`] takes it.
pub fn begin(start: &Receiver<(Job, bool)>, cx: &mut App) {
    let (job, has_crashed) = start.recv_timeout(LOG_LIMIT).unwrap_or_else(|_| (Job::start(events::APP), false));
    cx.set_global(Life(job));
    if has_crashed {
        cx.set_global(Crashed);
    }
}

/// The job of the whole app, to end it.
pub fn life(cx: &mut App) -> Job {
    cx.remove_global::<Life>().0
}

/// Opens the first window. Its time counts from the start of the app.
pub fn open_first_window(ask: Ask, cx: &mut App) {
    let job = cx.global::<Life>().0.first_part(events::APP_WINDOW);
    open_window(ask, job, cx);
}

/// Everything that could make the first frame late. Called once a window is on screen.
pub fn after_first_frame(cx: &mut App) {
    if cx.has_global::<Waiting>() {
        start_work(cx);
    }
    // Tests have nothing to start.
    if !cx.has_global::<Working>() {
        return;
    }
    background::follow(cx);
    window::open_waiting(cx);
    sharing::follow(cx);
    if let Some(code) = std::mem::take(&mut cx.global_mut::<Working>().problem) {
        window::tell(window::settings_problem(code), cx);
    }
    if cx.has_global::<Crashed>() {
        cx.remove_global::<Crashed>();
        window::tell("window.crashed", cx);
    }
    super::portable::tell_read_only(cx);
    summon::say_if_taken(cx);
    updates::window_opened(cx);
    settings::show_first_run(cx);
    if std::mem::take(&mut cx.global_mut::<Working>().checks_takeover) {
        settings::check_takeover(cx);
    }
}

/// What the app does besides drawing: the index, and listening for later starts. Done once.
pub fn start_work(cx: &mut App) {
    let later = cx.remove_global::<Waiting>().0;
    let engine = Backend::engine(cx);
    // A copy for a test, a private one and one in a folder leave what Windows starts alone.
    let is_the_users = std::env::var_os(instance::DATA).is_none() && !engine.is_private && !super::is_portable(cx);
    cx.set_global(Working { problem: engine.settings.problem(), checks_takeover: is_the_users });
    engine.search.start(&engine.settings);
    taskbar::start(cx);
    follow_windows(cx);
    follow_add_ons(cx);
    if is_the_users {
        explorer::refresh_program();
    }
    // Another thread deletes, and without one the next start does.
    cx.background_spawn(async move {
        private::clean_up(&std::env::temp_dir());
        engine.clean_up();
    })
    .detach();
    if let Some(later) = later {
        follow_later_starts(later.requests, cx);
    }
    super::rules::follow_rules(cx);
    if let Some(Life(life)) = cx.try_global() {
        life.step(".ready", None);
    }
}

/// Names each add-on that the app switched off, whatever it was doing for whom.
fn follow_add_ons(cx: &mut App) {
    let extensions = Backend::engine(cx).extensions;
    cx.spawn(async move |cx| {
        while let Some(stopped) = extensions.next_stopped().await {
            cx.update(|cx| {
                let why = match stopped.trouble {
                    Trouble::Slow => "window.add_on.slow",
                    Trouble::Crashed => "window.add_on.crashed",
                };
                window::say(t_with(why, &stopped.name), cx);
                super::follow_changes(cx);
            });
        }
    })
    .detach();
}

/// Until the task is dropped.
pub fn follow_settings(cx: &mut App) -> Task<()> {
    // Without a thread the settings are read at the next start.
    let Ok(news) = Backend::engine(cx).settings.watch() else { return Task::ready(()) };
    cx.spawn(async move |cx| {
        while let Some(news) = news.next().await {
            cx.update(|cx| match news {
                SettingsNews::Changed => super::follow_changes(cx),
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
                super::follow_changes(cx);
            });
        }
    })
    .detach();
}

fn follow_later_starts(requests: Running<Request>, cx: &mut App) {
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

/// Answers first: opening a window can take longer than a command or a newer copy waits.
fn started_again(request: Request, cx: &mut App) {
    if request.newer && cx.windows().is_empty() && !is_working(cx) {
        // One that waits no longer asks again.
        if request.leave() {
            quit_if_idle(cx);
        }
        return;
    }
    if let Ask::Run { action, on } = &request.ask {
        return run_action(&request, action_named(action), on.as_deref(), cx);
    }
    if request.accept() && request.ask != Ask::Ready {
        open_window(request.ask, Job::start(events::APP_WINDOW), cx);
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
        Ask::Window | Ask::Ready | Ask::Run { .. } if cx.windows().is_empty() => return window::open_first(job, cx),
        Ask::Window | Ask::Ready | Ask::Run { .. } => return window::open(window::start_place(cx), job, cx).detach(),
        Ask::Import => return window::go_from_outside(Place::Tool(Tool::Import), job, cx),
        Ask::Folder(folder) => match folder.to_str().and_then(known) {
            Some(place) => return window::go_from_outside(place, job, cx),
            None => (folder, false, None),
        },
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

#[cfg(test)]
#[path = "../../tests/unit/app/start.rs"]
mod tests;
