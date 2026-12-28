//! Servers that the user added. Their folders are paths like those on this PC, see [`places`].
//!
//! A plugin speaks with the servers. Without it only they are missing.

pub(crate) mod copies;
pub(crate) mod places;
#[cfg(test)]
#[path = "../../tests/unit/remote/small_server.rs"]
pub(crate) mod small_server;

use std::{io, ops::Deref, sync::Arc};

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
    navigation::{is_server_name, remote_path},
};
use backend_system::{operations::OperationError, security::secrets};
use plugin_api::{
    Plugin,
    remote::{Answer, Question, codes},
};

pub use backend_core::settings::{Server, ServerKind};

/// Reasons that come from this side of the plugin.
const OWN: [&str; 7] = [
    "no_remote_part",
    "no_user",
    "password_not_forgotten",
    "password_not_saved",
    "remote_part_ended",
    "too_large",
    "unknown_server",
];

/// Every reason that only servers have, such as "wrong_password". The app must have words for each.
pub fn reasons() -> impl Iterator<Item = &'static str> {
    let is_only_here = |code: &&str| matches!(places::reason(code), OperationError::Remote(_));
    codes::ALL.into_iter().filter(is_only_here).chain(OWN)
}

use copies::Copies;

use crate::{Events, Running, Shared, settings::SettingsStore};

/// Asks the plugin `remote`. Cheap to clone.
#[derive(Clone)]
pub struct Remote(Arc<Inner>);

/// What all clones share.
pub struct Inner {
    plugin: Plugin,
    settings: SettingsStore,
    copies: Copies,
    /// The name of this window when it is a private one. Then no password stays.
    private: Option<String>,
}

/// How signing in went. Always one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connected {
    /// This folder can be opened now.
    To(ItemPath),
    /// Windows has none for this server, or a wrong one.
    NeedsPassword { was_wrong: bool },
    /// Nothing was sent yet. The user must say yes to the server itself, and see a warning when it is another
    /// one than before.
    Identity { shown: String, is_changed: bool },
    /// A short fixed reason.
    Failed(&'static str),
}

/// A server as the user filled it in.
#[derive(Clone)]
pub struct NewServer {
    /// What it was called before. `None` for one more.
    pub before: Option<String>,
    pub server: Server,
    /// Empty keeps the one that Windows has.
    pub password: String,
    /// Otherwise Windows forgets it when the user signs out.
    pub is_kept: bool,
}

impl Deref for Remote {
    type Target = Inner;

    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl Remote {
    pub(crate) fn new(shared: &Shared, settings: &SettingsStore) -> Self {
        Self::with_plugin(shared, settings, Plugin::new("remote", &shared.data))
    }

    pub(crate) fn with_plugin(shared: &Shared, settings: &SettingsStore, plugin: Plugin) -> Self {
        let copies = Copies::new(shared);
        let remote =
            Self(Arc::new(Inner { plugin, settings: settings.clone(), copies, private: shared.private_name() }));
        places::register(&remote);
        remote
    }

    /// In the user's order.
    pub fn servers(&self) -> Vec<Server> {
        self.settings.read(|settings| settings.servers.clone())
    }

    pub fn server(&self, name: &str) -> Option<Server> {
        self.settings.read(|settings| settings.servers.iter().find(|server| is_same(&server.name, name)).cloned())
    }

    /// Signs in.
    pub fn connect(&self, name: &str) -> io::Result<Running<Connected>> {
        let (remote, name) = (self.clone(), name.to_owned());
        Running::start("connect", move |events, cancel| {
            let Some(server) = remote.server(&name) else {
                events.send(Connected::Failed("unknown_server"));
                return;
            };
            let job = Job::start(events::REMOTE_OPEN);
            let question = Question::Connect(server.clone());
            let answer = places::ask(&remote, &question, &|| cancel.is_stopped(), &mut |_| {});
            let connected = match answer {
                Ok(Answer::Connected { folder }) => Connected::To(remote_path(&server.name, &folder)),
                Ok(Answer::Identity { shown }) => Connected::Identity { shown, is_changed: server.identity.is_some() },
                Ok(_) => Connected::Failed("failed"),
                Err(OperationError::Remote(codes::NEEDS_PASSWORD)) => Connected::NeedsPassword { was_wrong: false },
                Err(OperationError::Remote(codes::WRONG_PASSWORD)) => Connected::NeedsPassword { was_wrong: true },
                Err(reason) => Connected::Failed(reason.code()),
            };
            match &connected {
                Connected::To(_) => job.done(None),
                Connected::NeedsPassword { .. } => job.failed("needs_password"),
                Connected::Identity { .. } => job.failed("unknown_identity"),
                // Without an ending the log says "cancelled".
                Connected::Failed("cancelled") => drop(job),
                Connected::Failed(code) => job.failed(code),
            }
            events.send(connected);
        })
    }

    /// Remembers that the user said yes to this server. Sends a short reason when that could not be saved.
    pub fn trust(&self, name: &str, identity: String) -> io::Result<Running<&'static str>> {
        let name = name.to_owned();
        self.settings.change_later(move |settings| {
            if let Some(server) = settings.servers.iter_mut().find(|server| is_same(&server.name, &name)) {
                server.identity = Some(identity);
            }
        })
    }

    /// Gives Windows the password of a server. Sends a short reason when that did not work, and then ends.
    pub fn set_password(&self, name: &str, password: String, is_kept: bool) -> io::Result<Running<&'static str>> {
        let (window, name) = (self.private.clone(), name.to_owned());
        let is_kept = is_kept && window.is_none();
        let remote = self.clone();
        Running::start("password", move |events, _| {
            if window.is_some() {
                let only_in = window.clone();
                let of = name.clone();
                // From now on the one that the usual copy has is not used any more, and stays as it is.
                let saving = remote.settings.change_later(move |settings| {
                    if let Some(server) = settings.servers.iter_mut().find(|server| is_same(&server.name, &of)) {
                        server.only_in = only_in;
                    }
                });
                if let Some(code) = saving.map_or(Some("password_not_saved"), |saving| saving.next_blocking()) {
                    events.send(code);
                }
            }
            let saved = remote.server(&name).ok_or("unknown_server").and_then(|server| {
                secrets::save(&server.secret(), &password, is_kept).map_err(|_| "password_not_saved")
            });
            tell(events, saved);
        })
    }

    /// Why a server cannot be saved like this. `None` when it can.
    pub fn problem(&self, new: &NewServer) -> Option<&'static str> {
        let NewServer { before, server, .. } = new;
        let is_other = |other: &str| before.as_deref().is_none_or(|before| !is_same(before, other));
        if !is_server_name(&server.name) {
            Some("bad_name")
        } else if self.server(&server.name).is_some_and(|other| is_other(&other.name)) {
            Some("name_taken")
        } else if server.kind == ServerKind::Sftp && server.user.is_empty() {
            Some("no_user")
        } else if !server.is_usable() {
            Some("bad_address")
        } else {
            None
        }
    }

    /// Adds or changes a server. Sends a short reason when something could not be saved.
    pub fn save(&self, new: NewServer) -> io::Result<Running<&'static str>> {
        if let Some(problem) = self.problem(&new) {
            return Running::start("server", move |events, _| _ = events.send(problem));
        }
        let NewServer { before, mut server, password, is_kept } = new;
        let old = before.and_then(|before| self.server(&before));
        // Another address is another server, so the yes to the old one does not count for it.
        let is_same_server =
            |old: &Server| (&old.host, old.port(), old.kind) == (&server.host, server.port(), server.kind);
        server.identity = old.as_ref().filter(|old| is_same_server(old)).and_then(|old| old.identity.clone());
        let (is_kept, is_new) = (is_kept && self.private.is_none(), !password.is_empty());
        server.only_in = if is_new { self.private.clone() } else { old.as_ref().and_then(|old| old.only_in.clone()) };
        let remote = self.clone();
        let saved = server.clone();
        let old_name = old.as_ref().map(|old| old.name.clone());
        // In memory now, so that the caller can open the server at once.
        let saving = self.settings.change_later(move |settings| {
            let place = settings.servers.iter().position(|one| Some(&one.name) == old_name.as_ref());
            match place.and_then(|at| settings.servers.get_mut(at)) {
                Some(place) => *place = saved,
                None => settings.servers.push(saved),
            }
        })?;
        Running::start("server", move |events, _| {
            if !password.is_empty() {
                tell(events, secrets::save(&server.secret(), &password, is_kept).map_err(|_| "password_not_saved"));
            }
            if let Some(old) = old {
                remote.forget_password(&old, events);
            }
            if let Some(code) = saving.next_blocking() {
                events.send(code);
            }
        })
    }

    /// Takes a server off the list, with its password. Nothing on the server changes.
    pub fn remove(&self, name: &str) -> io::Result<Running<&'static str>> {
        let Some(server) = self.server(name) else { return Running::start("server", |_, _| {}) };
        let gone = server.name.clone();
        let saving = self.settings.change_later(move |settings| settings.servers.retain(|one| one.name != gone))?;
        let remote = self.clone();
        Running::start("server", move |events, _| {
            remote.forget_password(&server, events);
            if let Some(code) = saving.next_blocking() {
                events.send(code);
            }
        })
    }

    /// Unless a server that is still on the list has the same account, or a private window did not make it.
    fn forget_password(&self, old: &Server, events: &Events<&'static str>) {
        if old.only_in == self.private && !self.servers().iter().any(|server| server.secret() == old.secret()) {
            tell(events, secrets::forget(&old.secret()).map_err(|_| "password_not_forgotten"));
        }
    }
}

/// Names are parts of paths, and there capital letters make no difference.
fn is_same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

fn tell(events: &Events<&'static str>, result: Result<(), &'static str>) {
    if let Err(code) = result {
        events.send(code);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/remote.rs"]
mod tests;
