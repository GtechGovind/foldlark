//! Sends files to phones and PCs nearby, and receives them. `plugins/sharing` does the work, and starts only when
//! something here is called.
//!
//! Every reason that arrives is a code for the language file.

use std::{collections::HashMap, io, path::PathBuf, sync::Arc, time::Duration};

use backend_core::{
    logs::{Job, events},
    settings::KnownDevice,
};
use backend_system::{network, security::secrets, shell::instance::data_folder};
use plugin_api::{
    Plugin, PluginError,
    sharing::{Key, MOST_KNOWN, Question},
};
use serde::de::DeserializeOwned;

pub use backend_system::network::{Receiving, Shareable};
pub use plugin_api::sharing::{Device, Kind, Known, Met, Nearby, Page, Request, Step};

use crate::{Cancel, Events, Running, Shared, settings::SettingsStore};

/// These questions stay open as long as the user wants. When the program ends we hear it at once.
const NO_LIMIT: Duration = Duration::MAX;
const ANSWER_LIMIT: Duration = Duration::from_secs(10);
/// A plugin that broke is started again after this time.
const PAUSE: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub struct Sharing {
    plugin: Arc<Plugin>,
    settings: SettingsStore,
    /// A private window and a copy that runs from a folder leave nothing on this PC.
    remembers: bool,
}

impl Sharing {
    pub(crate) fn new(shared: &Shared, settings: &SettingsStore) -> Self {
        let remembers = !data_folder().is_portable;
        Self { remembers, ..Self::with(Plugin::new("sharing", &shared.data), settings) }
    }

    /// Every device is a stranger from now on.
    pub(crate) fn forgetful(self) -> Self {
        Self { remembers: false, ..self }
    }

    pub(crate) fn with(plugin: Plugin, settings: &SettingsStore) -> Self {
        Self { plugin: Arc::new(plugin), settings: settings.clone(), remembers: true }
    }

    /// Those the user remembered, with their keys. Reads Windows' store, so not for the window.
    fn known(&self) -> Option<Vec<Known>> {
        if !self.remembers {
            return None;
        }
        let devices = self.settings.read(|settings| settings.known_devices.clone());
        let key = |device: KnownDevice| {
            let key = Key(secrets::read(&device.secret()).ok()??);
            Some(Known { id: device.id, key })
        };
        Some(devices.into_iter().filter_map(key).collect())
    }

    /// Remembers a device from now on, under `name`. It takes the place of an older one with that name, and with too
    /// many the oldest goes. Sends a short reason when that did not work, and then ends.
    pub fn remember(&self, device: Known, name: String) -> io::Result<Running<&'static str>> {
        let store = self.settings.clone();
        Running::start("remember device", move |events, _| {
            let new = KnownDevice { id: device.id, name, is_trusted: false };
            if secrets::save(&new.secret(), &device.key.0, true).is_err() {
                events.send("not_remembered");
                return;
            }
            let mut gone = Vec::new();
            let saved = store.change(|settings| {
                let known = &mut settings.known_devices;
                gone.extend(known.extract_if(.., |old| old.id == new.id || old.name == new.name));
                gone.extend(known.drain(..(known.len() + 1).saturating_sub(MOST_KNOWN)));
                known.push(new.clone());
            });
            if saved.is_err() {
                events.send("not_remembered");
                return;
            }
            for old in gone.iter().filter(|old| old.id != new.id) {
                // Without its line in the settings nobody uses it.
                let _ = secrets::forget(&old.secret());
            }
        })
    }

    /// The device is a stranger again. Sends a short reason when that did not work, and then ends.
    pub fn forget(&self, id: &str) -> io::Result<Running<&'static str>> {
        let device = KnownDevice { id: id.into(), ..KnownDevice::default() };
        let saving = self.settings.change_later(|settings| settings.known_devices.retain(|one| one.id != id))?;
        Running::start("forget device", move |events, _| {
            let is_gone = secrets::forget(&device.secret()).is_ok();
            if saving.next_blocking().is_some() || !is_gone {
                events.send("not_forgotten");
            }
        })
    }

    /// While this runs, devices nearby see this PC, and what they send is offered as [`Nearby::Request`]. With
    /// `search` it also looks for them. Accepted files are saved in `into`.
    pub fn nearby(&self, into: PathBuf, search: bool) -> io::Result<Running<Nearby>> {
        let (plugin, sharing) = (self.plugin.clone(), self.clone());
        Running::start("nearby", move |events, cancel| {
            let Ok(stop) = cancel.signal() else { return };
            let known = sharing.known();
            loop {
                let mut incoming = Incoming::default();
                let question = Question::Nearby { into: into.clone(), search, known: known.clone() };
                let ended = ask(&plugin, &question, cancel, &mut |event| {
                    incoming.log(&event);
                    events.send(event);
                });
                let Err(error) = ended else { return };
                incoming.lose(events);
                match error {
                    PluginError::Stopped => return,
                    // It is started again, and gives up by itself when that does not help.
                    PluginError::Broken | PluginError::TooSlow => {
                        events.send(Nearby::Devices(Vec::new()));
                        if stop.wait(PAUSE) {
                            return;
                        }
                    }
                    error => {
                        events.send(Nearby::Limited(reason(&error)));
                        return;
                    }
                }
            }
        })
    }

    /// Sends files and folders to a device that [`Self::nearby`] found and that is not [`Kind::Windows`]. When it was
    /// shown as a known one, it has to prove that. The last event is [`Step::Done`] or [`Step::Failed`].
    pub fn send(&self, device: Device, items: Vec<PathBuf>) -> io::Result<Running<Step>> {
        let (plugin, sharing) = (self.plugin.clone(), self.clone());
        Running::start("send", move |events: &Events<_>, cancel: &Cancel| {
            let job = Job::start(events::SHARE_SEND);
            let files = items.len() as u64;
            let question = Question::Send { device: device.id, only: device.known, items, known: sharing.known() };
            let sent = ask(&plugin, &question, cancel, &mut |step| _ = events.send(step));
            match sent {
                Ok(()) => {
                    job.done(Some(files));
                    events.send(Step::Done { files, first: None });
                }
                // The log then says "cancelled".
                Err(PluginError::Stopped) => drop(job),
                Err(error) => {
                    let code = reason(&error);
                    job.failed(fixed(&code));
                    events.send(Step::Failed(code));
                }
            }
        })
    }

    /// Opens a page for one phone: to take `items`, or without any to give files to this PC. It ends when the page
    /// closes. An error arrives as [`Nearby::Limited`] before that.
    pub fn page(&self, items: Vec<PathBuf>, into: PathBuf) -> io::Result<Running<Nearby>> {
        let plugin = self.plugin.clone();
        Running::start("share-page", move |events, cancel| {
            let job = Job::start(events::SHARE_PAGE);
            let mut incoming = Incoming::default();
            let question = Question::Page { items, into };
            let ended = ask(&plugin, &question, cancel, &mut |event| {
                incoming.log(&event);
                events.send(event);
            });
            match ended {
                Ok(()) => job.done(None),
                Err(PluginError::Stopped) => drop(job),
                Err(error) => {
                    let code = reason(&error);
                    job.failed(fixed(&code));
                    incoming.lose(events);
                    events.send(Nearby::Limited(code));
                }
            }
        })
    }

    /// The user's answer to a request. A "no" also stops one that runs. Sends an error code when it failed.
    pub fn answer(&self, request: u64, accept: bool) -> io::Result<Running<String>> {
        let plugin = self.plugin.clone();
        Running::start("share-answer", move |events, _| {
            let question = Question::Answer { request, accept };
            let answered: Result<(), _> = plugin.call(&question, ANSWER_LIMIT, &|| false, &mut |()| {});
            if let Err(error) = answered {
                events.send(reason(&error));
            }
        })
    }

    /// Whether Windows itself takes files from other PCs.
    pub fn windows_receiving(&self) -> io::Result<Running<Receiving>> {
        Running::start("windows-sharing", |events, _| _ = events.send(network::receiving()))
    }

    /// Gets files ready for [`Self::show_windows`].
    pub fn for_windows(
        &self,
        items: Vec<PathBuf>,
        title: String,
    ) -> io::Result<Running<Result<Shareable, &'static str>>> {
        Running::start("windows-share", move |events, _| {
            let ready = Shareable::new(&items, title);
            events.send(ready.map_err(|reason| reason.code()));
        })
    }

    /// Shows Windows' own share window over the active one. Windows needs this on the window's thread.
    ///
    /// Call it from `cx.spawn` and outside of any `update`, because the window gets events meanwhile.
    pub fn show_windows(&self, files: Shareable) -> Result<(), &'static str> {
        let job = Job::start(events::SHARE_SEND);
        match network::show_sheet(files) {
            Ok(()) => {
                job.done(None);
                Ok(())
            }
            Err(reason) => {
                job.failed(reason.code());
                Err(reason.code())
            }
        }
    }
}

/// Asks something that goes on until it is done or stopped.
fn ask<P: DeserializeOwned>(
    plugin: &Plugin,
    question: &Question,
    cancel: &Cancel,
    on_part: &mut dyn FnMut(P),
) -> Result<(), PluginError> {
    plugin.call(question, NO_LIMIT, &|| cancel.is_stopped(), on_part)
}

/// What the plugin said, or what is wrong with the plugin.
fn reason(error: &PluginError) -> String {
    match error {
        PluginError::Failed(code) => code.clone(),
        error => error.code().into(),
    }
}

/// The log takes only texts of our own, and never one that came from another program.
fn fixed(code: &str) -> &'static str {
    const KNOWN: [&str; 26] = [
        "access_denied",
        "can_go_on",
        "cancelled",
        "cancelled_there",
        "cloud_only",
        "connection_lost",
        "crypto_failed",
        "damaged",
        "disk_full",
        "disk_full_there",
        "file_changed",
        "folder_locked",
        "folder_missing",
        "handshake_failed",
        "no_answer",
        "no_network",
        "not_found",
        "not_reachable",
        "not_supported_there",
        "plugin_broken",
        "plugin_gave_up",
        "plugin_missing",
        "plugin_too_slow",
        "refused",
        "too_many",
        "write_failed",
    ];
    KNOWN.into_iter().find(|known| *known == code).unwrap_or("plugin_failed")
}

/// Requests that are open, with their place in the log.
#[derive(Default)]
struct Incoming(HashMap<u64, Job>);

impl Incoming {
    fn log(&mut self, event: &Nearby) {
        match event {
            Nearby::Request(request) => _ = self.0.insert(request.id, Job::start(events::SHARE_RECEIVE)),
            Nearby::Receiving { request, step: Step::Done { files, .. } } => {
                if let Some(job) = self.0.remove(request) {
                    job.done(Some(*files));
                }
            }
            Nearby::Receiving { request, step: Step::Failed(code) } => {
                if let Some(job) = self.0.remove(request) {
                    job.failed(fixed(code));
                }
            }
            _ => {}
        }
    }

    /// The program is gone and cannot say how they ended.
    fn lose(&mut self, events: &Events<Nearby>) {
        for (request, job) in self.0.drain() {
            job.failed("connection_lost");
            events.send(Nearby::Receiving { request, step: Step::Failed("connection_lost".into()) });
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/sharing.rs"]
mod tests;
