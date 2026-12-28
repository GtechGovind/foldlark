//! Starts the app and holds what every screen needs.

mod background;
mod command_line;
mod commands;
mod keys;
mod look;
pub(crate) mod portable;
mod start;

use std::{path::PathBuf, time::Duration};

use backend_core::logs::{self, events};
use backend_engine::{
    Engine, explorer,
    instance::{self, Ask, Start},
};
use gpui::{App, Global, QuitMode, WindowingRequest};

pub use background::window_closed;
pub use commands::{Command, FileWork, Run};
pub use keys::action_for_key;
pub use look::{apply_look, change_settings};
pub use portable::is_portable;
pub use start::after_first_frame;
#[cfg(test)]
pub use start::follow_settings;

use crate::ui;
use command_line::Wish;

/// The variable with another data folder, for tests.
const DATA: &str = "FOLDLARK_DATA";
/// The name of the app's folder and of the pipe between its copies.
const NAME: &str = "Foldlark";

/// The one engine, for every screen: `Backend::engine(cx)`.
pub struct Backend(Engine);

impl Global for Backend {}

impl Backend {
    pub fn engine(cx: &App) -> Engine {
        cx.global::<Self>().0.clone()
    }

    /// Used at start, and by tests with a temporary folder.
    pub fn install(engine: Engine, cx: &mut App) {
        cx.set_global(Self(engine));
    }
}

/// Opens the first window and runs until the user quits, or until the last window closes when the app
/// should not stay ready. When a copy runs already, that one does the work.
pub fn run() {
    let ask = match command_line::read(std::env::args_os().skip(1)) {
        Wish::App(ask) => ask,
        // Nobody is there to read an error of these two. Windows itself says what is wrong with a place.
        Wish::Special(place) => {
            let _ = explorer::show_special(&place);
            return;
        }
        Wish::GiveBack => std::process::exit(i32::from(explorer::give_back_now().is_err())),
    };
    let (data, name, is_portable) = data_folder();
    let listener = match instance::start_or_hand_over(&name, &ask) {
        Start::First(listener) => Some(listener),
        // Without a window, nobody could reach this copy.
        Start::NoAnswer if ask == Ask::Ready => return,
        Start::NoAnswer => None,
        Start::HandedOver => return,
    };
    let mut copy = is_portable.then(|| portable::copy_when_read_only(&data)).flatten();
    let is_read_only = copy.is_some();
    let data = copy.as_ref().map_or(data, |copy| copy.data.clone());
    let start = start::start_logs(data.join("logs"));
    logs::ledger::keep(&data, "app");
    let engine = Engine::new(&data);
    engine.last_session.prepare();
    let mut app = gpui_platform::application().with_assets(ui::icons::Icons).with_quit_mode(QuitMode::Explicit);
    if ask == Ask::Ready {
        app = app.with_windowing(WindowingRequest::Headless);
    }
    app.run(move |cx: &mut App| {
        if is_portable {
            portable::install(is_read_only, cx);
        } else {
            // Windows' registry holds this name once the app shows a message of Windows.
            cx.set_app_identity(NAME, NAME);
        }
        gpui_component::init(cx);
        ui::theme::allow_mica(instance::can_draw_mica(), cx);
        Backend::install(engine, cx);
        look::apply_look(cx);
        cx.set_global(start::LaterStarts(listener));
        cx.on_window_closed(|cx, _| background::window_closed(cx)).detach();
        cx.on_app_quit(move |cx| {
            let copy = copy.take();
            crate::window::quit(cx);
            let engine = Backend::engine(cx);
            cx.background_executor().spawn(async move {
                // Such as where the window was. Without a disk to write to, nothing more can be done.
                let _ = engine.settings.change(|_| ());
                engine.last_session.finish();
                engine.workspaces.finish();
                engine.search.close();
                engine.close();
                logs::note(events::APP_STOP);
                logs::flush(Duration::from_millis(500));
                // The last, because everything above still writes to it.
                drop(copy);
            })
        })
        .detach();
        let job = start::start_job(&start);
        if ask == Ask::Ready {
            start::start_work(cx);
            background::rest(cx);
            job.done(None);
        } else {
            start::open_window(ask, job, cx);
        }
    });
}

/// Settings, database, logs and saved pictures live here. Also the name that all copies with this data
/// share, and whether the app runs from a folder with everything beside it.
///
/// Speed tests give another folder, so that they touch neither the user's data nor their running copy.
fn data_folder() -> (PathBuf, String, bool) {
    if let Some(folder) = std::env::var_os(DATA) {
        let name = folder.to_string_lossy().replace(['\\', '/', ':'], "-");
        return (folder.into(), name, false);
    }
    if let Some((folder, name)) = portable::folder() {
        return (folder, name, true);
    }
    let local = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    (local.join(NAME), NAME.into(), false)
}
