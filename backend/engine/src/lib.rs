//! The one door between the window and everything else.
//!
//! Each area is one field of [`Engine`] and one file or folder here. Methods return at once,
//! and results arrive through the events of a [`Running`] job.

pub mod connections;
pub mod drives;
pub mod explorer;
pub mod files;
pub mod home;
mod index;
pub mod last_session;
pub mod media;
pub mod operations;
pub mod places;
pub mod portable;
mod running;
pub mod search;
mod session;
pub mod settings;
mod shared;
pub mod shell;
pub mod terminal;
pub mod workspaces;

use std::path::Path;

pub use backend_system::shell::instance;
pub use running::{Cancel, Events, Running};
pub(crate) use shared::Shared;

/// Everything the window may ask for. Cheap to clone.
#[derive(Clone)]
pub struct Engine {
    pub connections: connections::Connections,
    pub drives: drives::Drives,
    pub files: files::Files,
    pub home: home::Home,
    pub last_session: last_session::LastSession,
    pub media: media::Media,
    pub operations: operations::Operations,
    pub places: places::Places,
    pub search: search::Search,
    pub settings: settings::SettingsStore,
    pub shell: shell::Shell,
    pub workspaces: workspaces::Workspaces,
    shared: Shared,
}

impl Engine {
    /// `data` is the app's own folder. Nothing slow happens here: files open when first needed.
    pub fn new(data: &Path) -> Self {
        let shared = Shared::new(data);
        Self {
            connections: connections::Connections::new(&shared),
            drives: drives::Drives,
            files: files::Files,
            home: home::Home::new(&shared),
            last_session: last_session::LastSession::new(&shared),
            media: media::Media::new(&shared),
            operations: operations::Operations::new(&shared),
            places: places::Places::new(&shared),
            search: search::Search::new(&shared),
            settings: settings::SettingsStore::new(&shared),
            shell: shell::Shell,
            workspaces: workspaces::Workspaces::new(&shared),
            shared,
        }
    }

    /// Lets go of the database, for the end of the app.
    pub fn close(&self) {
        self.shared.close();
    }
}
