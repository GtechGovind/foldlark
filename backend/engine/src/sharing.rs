//! Sends files to phones and PCs near by, and receives them. `plugins/sharing` does the work, and starts only when
//! something here is called.
//!
//! Every reason that arrives is a code for the language file.

use std::{
    collections::HashMap,
    io,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use backend_core::logs::{Job, events};
use backend_system::network;
use plugin_api::{Plugin, PluginError, sharing::Question};
use serde::de::DeserializeOwned;

pub use backend_system::network::{Receiving, Shareable};
pub use plugin_api::sharing::{Device, Kind, Nearby, Page, Request, Step};

use crate::{Cancel, Events, Running, Shared};

/// These questions stay open as long as the user wants. When the program ends we hear it at once.
const NO_LIMIT: Duration = Duration::MAX;
const ANSWER_LIMIT: Duration = Duration::from_secs(10);
/// A plugin that broke is started again after this time.
const PAUSE: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub struct Sharing(Arc<Plugin>);

impl Sharing {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self(Arc::new(Plugin::new("sharing", &shared.data)))
    }

    #[cfg(test)]
    pub(crate) fn with(plugin: Plugin) -> Self {
        Self(Arc::new(plugin))
    }

    /// While this runs, devices near by see this PC, and what they send is offered as [`Nearby::Request`]. With
    /// `search` it also looks for them. Accepted files are saved in `into`.
    pub fn nearby(&self, into: PathBuf, search: bool) -> io::Result<Running<Nearby>> {
        let plugin = self.0.clone();
        Running::start("nearby", move |events, cancel| {
            loop {
                let mut incoming = Incoming::default();
                let question = Question::Nearby { into: into.clone(), search };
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
                        let next = Instant::now() + PAUSE;
                        while Instant::now() < next && !cancel.is_stopped() {
                            thread::sleep(PAUSE / 20);
                        }
                        if cancel.is_stopped() {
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

    /// Sends files and folders to a device that [`Self::nearby`] found and that is not [`Kind::Windows`]. The last
    /// event is [`Step::Done`] or [`Step::Failed`].
    pub fn send(&self, device: String, items: Vec<PathBuf>) -> io::Result<Running<Step>> {
        let plugin = self.0.clone();
        Running::start("send", move |events: &Events<_>, cancel: &Cancel| {
            let job = Job::start(events::SHARE_SEND);
            let files = items.len() as u64;
            let question = Question::Send { device, items };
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
        let plugin = self.0.clone();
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
        let plugin = self.0.clone();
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
    const KNOWN: [&str; 25] = [
        "access_denied",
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
