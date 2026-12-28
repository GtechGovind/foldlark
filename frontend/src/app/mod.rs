//! Starts the app and holds what every screen needs.

mod background;
mod command_line;
mod commands;
mod dialogs;
mod keys;
mod look;
mod start;
mod summon;
pub mod updates;

use std::time::Duration;

use backend_core::logs::{self, events};
use backend_engine::{
    Engine, explorer,
    instance::{self, Ask, NAME, Start},
};
use gpui::{App, Global, QuitMode, WindowingRequest};

pub use background::window_closed;
pub use commands::{Command, FileWork, Run};
pub use keys::action_for_key;
pub use look::{apply_look, change_settings};
pub use start::after_first_frame;
#[cfg(test)]
pub use start::follow_settings;
pub use summon::is_taken as summon_is_taken;

use crate::ui;
use command_line::Wish;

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
    let (data, name) = instance::data_folder();
    let listener = match instance::start_or_hand_over(&name, &ask) {
        Start::First(listener) => Some(listener),
        // Without a window, nobody could reach this copy.
        Start::NoAnswer if ask == Ask::Ready => return,
        Start::NoAnswer => None,
        Start::HandedOver => return,
    };
    let start = start::start_logs(data.join("logs"));
    let engine = Engine::new(&data);
    let mut app = gpui_platform::application().with_assets(ui::icons::Icons).with_quit_mode(QuitMode::Explicit);
    if ask == Ask::Ready {
        app = app.with_windowing(WindowingRequest::Headless);
    }
    app.run(move |cx: &mut App| {
        cx.set_app_identity(NAME, NAME);
        gpui_component::init(cx);
        ui::theme::allow_mica(instance::can_draw_mica(), cx);
        Backend::install(engine, cx);
        look::apply_look(cx);
        cx.set_global(start::LaterStarts(listener));
        cx.on_window_closed(|cx, _| background::window_closed(cx)).detach();
        cx.on_app_quit(|cx| {
            let (search, settings) = (Backend::engine(cx).search, Backend::engine(cx).settings);
            cx.background_executor().spawn(async move {
                // Such as where the window was. Without a disk to write to, nothing more can be done.
                let _ = settings.change(|_| ());
                search.close();
                logs::note(events::APP_STOP);
                logs::flush(Duration::from_millis(500));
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
