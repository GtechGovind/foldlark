//! Starts the app and holds what every screen needs.

mod answers;
mod background;
mod command_line;
mod commands;
mod dialogs;
mod keys;
mod look;
mod own_theme;
pub(crate) mod portable;
mod quit;
mod rules;
mod start;
mod summon;
pub mod taskbar;
pub mod updates;

use std::{path::Path, sync::atomic::Ordering, time::Duration};

use backend_core::logs::{self, events};
use backend_engine::{
    Engine, ease, explorer,
    instance::{self, Ask, NAME, Start},
    portable::ReadOnlyCopy,
    private::PrivateFolder,
};
use gpui::{App, Global, QuitMode, WindowingRequest};

pub use answers::{answer, read_each, read_each_in, read_to_end};
pub use background::window_closed;
pub use commands::{Arrive, Command, FileWork, Organising, Run, run_later};
pub use keys::{action_for_key, press_of};
pub use look::{apply_look, change_settings, follow_changes, set_touch_mode};
pub use portable::is_portable;
pub use quit::{is_working, quit, quit_if_idle};
pub use start::after_first_frame;
#[cfg(test)]
pub use start::follow_settings;
pub use summon::is_taken as summon_is_taken;

use crate::ui::{self, text::t};
use command_line::Wish;
use start::LaterStarts;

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
        Wish::Private => return run_private(),
        // Nobody is there to read an error of these two. Windows itself says what is wrong with a place.
        Wish::Special(place) => {
            let _ = explorer::show_special(&place);
            return;
        }
        Wish::GiveBack => std::process::exit(i32::from(explorer::give_back_now().is_err())),
    };
    let instance::DataFolder { path: data, name, is_portable } = instance::data_folder();
    let later = match instance::start_or_hand_over(&name, &ask) {
        Start::First(listener) => start::listen(listener),
        // Without a window, nobody could reach this copy.
        Start::NoPipe | Start::NoAnswer if ask == Ask::Ready => return,
        Start::NoPipe => None,
        Start::NoAnswer => return without_app(&ask),
        Start::HandedOver => return,
    };
    let copy = is_portable.then(|| portable::copy_when_read_only(&data)).flatten();
    let data = copy.as_ref().map_or(data, |copy| copy.data.clone());
    let own = Own { read_only: copy, _private: None };
    let engine = Engine::new(&data);
    if later.is_none() && !engine.is_alone() {
        return without_app(&ask);
    }
    run_with(engine, &data, ask, later, is_portable, own);
}

/// Two copies would write to the same files, so this one closes. A folder opens in File Explorer all the same.
fn without_app(ask: &Ask) {
    if let Ask::Folder(path) | Ask::Select(path) = ask
        && explorer::show_special(path.as_os_str()).is_ok()
    {
        return;
    }
    ui::language::follow_windows();
    instance::show_message(NAME, t("window.no_answer"));
}

/// Next to the copy that runs already. All it keeps is in a folder that is gone at the end.
fn run_private() {
    let data = instance::data_folder();
    let folder = match PrivateFolder::new(&std::env::temp_dir()) {
        Ok(folder) => folder,
        // Without a folder of its own it could leave traces. Nobody is there to read why.
        Err(_) => std::process::exit(1),
    };
    let Ok(engine) = Engine::private(&data.path, &folder) else { std::process::exit(1) };
    let path = folder.path.clone();
    let own = Own { read_only: None, _private: Some(folder) };
    run_with(engine, &path, Ask::Window, None, data.is_portable, own);
}

/// Folders that this copy of the app deletes when it ends.
struct Own {
    read_only: Option<ReadOnlyCopy>,
    /// Only kept until then.
    _private: Option<PrivateFolder>,
}

impl Own {
    fn is_deleted(&self) -> bool {
        self.read_only.is_some() || self._private.is_some()
    }
}

fn run_with(engine: Engine, data: &Path, ask: Ask, later: Option<LaterStarts>, is_portable: bool, own: Own) {
    let is_read_only = own.read_only.is_some();
    let start = start::start_logs(data.join("logs"));
    logs::ledger::keep(data, "app");
    engine.last_session.prepare();
    // Taken at the end, which can only come once.
    let mut own = Some(own);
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
        cx.set_global(ui::theme::WindowsEase(ease::Ease::read()));
        cx.set_global(ui::language::WindowsLanguages(ease::languages()));
        Backend::install(engine, cx);
        look::apply_look(cx);
        let is_ending = later.as_ref().map(|later| later.is_ending.clone());
        cx.set_global(start::Waiting(later));
        cx.on_window_closed(|cx, _| background::window_closed(cx)).detach();
        cx.on_app_quit(move |cx| {
            // Later starts wait from now on, and then read what is saved here.
            if let Some(is_ending) = &is_ending {
                is_ending.store(true, Ordering::Relaxed);
            }
            let own = own.take().filter(Own::is_deleted);
            crate::window::quit(cx);
            let life = start::life(cx);
            let engine = Backend::engine(cx);
            cx.background_executor().spawn(async move {
                // Such as where the window was. Without a disk to write to, nothing more can be done.
                let _ = engine.settings.save_now();
                engine.last_session.finish();
                engine.workspaces.finish();
                engine.close();
                life.step(".stop", None);
                life.done(None);
                logs::flush(Duration::from_millis(500));
                // GPUI waits only a moment for all of this, and a long list of files takes longest. When it is cut
                // off, the saved one is still there and the next start catches up.
                if own.is_none() {
                    engine.search.close();
                }
                // Last, so that nothing is written after it.
                drop(own);
            })
        })
        .detach();
        start::begin(&start, cx);
        if ask == Ask::Ready {
            start::start_work(cx);
            background::rest(cx);
        } else {
            start::open_first_window(ask, cx);
        }
    });
}

/// Opens a window, also when the app was only ready in the background.
pub fn open_window(cx: &mut App) {
    start::open_window(Ask::Window, logs::Job::start(events::APP_WINDOW), cx);
}
