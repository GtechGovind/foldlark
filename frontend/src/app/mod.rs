//! Starts the app and holds what every screen needs.

mod commands;
mod keys;
mod look;
mod start;

use std::{path::PathBuf, time::Duration};

use backend_core::{
    logs::{self, events},
    navigation::Place,
};
use backend_engine::{
    Engine,
    instance::{self, Start},
};
use gpui::{App, Global};

pub use commands::{Command, FileWork, Run};
pub use keys::action_for_key;
pub use look::{apply_look, change_settings};
pub use start::after_first_frame;
#[cfg(test)]
pub use start::follow_settings;

use crate::{ui, window};

/// The name of the app's folder and of the pipe between its copies.
const NAME: &str = "RustExplorer";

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

/// Opens the first window and runs until the last one closes. When a copy runs already, it takes over.
pub fn run() {
    let folder = start::folder_in_command();
    let listener = match instance::start_or_hand_over(NAME, folder.as_deref()) {
        Start::First(listener) => Some(listener),
        Start::NoAnswer => None,
        Start::HandedOver => return,
    };
    let data = data_folder();
    let start = start::start_logs(data.join("logs"));
    let engine = Engine::new(&data);
    gpui_platform::application().with_assets(ui::icons::Icons).run(move |cx: &mut App| {
        gpui_component::init(cx);
        ui::theme::allow_mica(instance::can_draw_mica(), cx);
        Backend::install(engine, cx);
        look::apply_look(cx);
        cx.set_global(start::LaterStarts(listener));
        cx.on_app_quit(|cx| {
            let search = Backend::engine(cx).search;
            cx.background_executor().spawn(async move {
                search.close();
                logs::note(events::APP_STOP);
                logs::flush(Duration::from_millis(500));
            })
        })
        .detach();
        window::open(folder.map_or(Place::Home, Place::Folder), start::start_job(&start), cx);
        cx.activate(true);
    });
}

/// Settings, database, logs and saved pictures live here.
fn data_folder() -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    local.join(NAME)
}
