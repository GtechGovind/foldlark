//! The order in which the app starts, and what waits until the first frame is on screen.

use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, sync_channel},
    thread,
    time::Duration,
};

use backend_core::{
    logs::{self, Job, events},
    navigation::{Place, typed_path},
};
use backend_engine::{
    Running,
    instance::{Listener, Request},
    settings::SettingsNews,
};
use gpui::{App, Global, Task};

use super::Backend;
use crate::{ui, window};

/// The window waits no longer than this for the log file. The app also works without logs.
const LOG_LIMIT: Duration = Duration::from_millis(50);

/// What hears of later starts of the app, until it is put to work after the first frame.
pub struct LaterStarts(pub Option<Listener>);

impl Global for LaterStarts {}

/// The folder in the command. Only its text is read here, not the disk.
pub fn folder_in_command() -> Option<PathBuf> {
    let text = std::env::args_os().nth(1)?;
    // A name that is not valid text is kept as it is.
    text.to_str().and_then(typed_path).or_else(|| std::path::absolute(text).ok())
}

/// Starts logging away from the window's thread, and then the job that ends with the first frame.
pub fn start_logs(folder: PathBuf) -> Receiver<Job> {
    let (sender, start) = sync_channel(1);
    // Without a thread the app runs without logs.
    let _ = thread::Builder::new().name("start logs".into()).spawn(move || {
        let _ = logs::start_logging(&folder, "app");
        // The window may have stopped waiting.
        let _ = sender.send(Job::start(events::APP));
    });
    start
}

/// The job from [`start_logs`], or a new one when the disk is slow.
pub fn start_job(start: &Receiver<Job>) -> Job {
    start.recv_timeout(LOG_LIMIT).unwrap_or_else(|_| Job::start(events::APP))
}

/// Everything that could make the first frame late. Called once it is on screen.
///
/// Does its work once. Later windows and tests have nothing left to start.
pub fn after_first_frame(cx: &mut App) {
    if !cx.has_global::<LaterStarts>() {
        return;
    }
    let listener = cx.remove_global::<LaterStarts>().0;
    let engine = Backend::engine(cx);
    engine.search.start(&engine.settings);
    if let Some(code) = engine.settings.problem() {
        window::tell(window::settings_problem(code), cx);
    }
    follow_settings(cx).detach();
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
                SettingsNews::Changed => {
                    ui::theme::apply(Backend::engine(cx).settings.read(|settings| settings.theme), cx);
                    window::settings_changed(cx);
                }
                SettingsNews::NotUsed(_) => window::tell("window.settings.edit_not_used", cx),
                SettingsNews::DatabaseReplaced => window::tell("window.database_replaced", cx),
            });
        }
    })
}

fn follow_later_starts(listener: Listener, cx: &mut App) {
    let listen = Running::start("later starts", |events, _| listener.run(&mut |request| events.send(request)));
    // Without a thread, a later start opens its own window after a second.
    let Ok(requests) = listen else { return };
    cx.spawn(async move |cx| {
        while let Some(request) = requests.next().await {
            cx.update(|cx| started_again(&request, cx));
        }
    })
    .detach();
}

/// A folder opens in the newest window. Without one, as from the Start menu, a new window opens.
fn started_again(request: &Request, cx: &mut App) {
    match request.folder.clone() {
        Some(folder) => window::open_from_outside(folder, cx),
        None => window::open(Place::Home, Job::start(events::APP), cx),
    }
    request.accept();
}
