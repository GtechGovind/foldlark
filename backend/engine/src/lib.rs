//! The one door between the window and everything else.
//!
//! Each area is one field of [`Engine`] and one file or folder here. Methods return at once,
//! and results arrive through the events of a [`Running`] job.

pub mod drives;
pub mod explorer;
pub mod files;
pub mod git;
pub mod home;
mod index;
pub mod media;
pub mod operations;
pub mod remote;
mod running;
pub mod search;
mod session;
pub mod settings;
mod shared;
pub mod shell;
mod unignored;

use std::path::Path;

pub use backend_system::shell::instance;
pub use running::{Cancel, Events, Running};
pub(crate) use shared::Shared;

/// Everything the window may ask for. Cheap to clone.
#[derive(Clone)]
pub struct Engine {
    pub drives: drives::Drives,
    pub files: files::Files,
    pub git: git::Git,
    pub home: home::Home,
    pub media: media::Media,
    pub operations: operations::Operations,
    pub remote: remote::Remote,
    pub search: search::Search,
    pub settings: settings::SettingsStore,
    pub shell: shell::Shell,
}

impl Engine {
    /// `data` is the app's own folder. Nothing slow happens here: files open when first needed.
    pub fn new(data: &Path) -> Self {
        let shared = Shared::new(data);
        let git = git::Git::new(data);
        let settings = settings::SettingsStore::new(&shared);
        Self {
            drives: drives::Drives,
            files: files::Files,
            git: git.clone(),
            home: home::Home::new(&shared),
            media: media::Media::new(&shared),
            operations: operations::Operations::new(&shared),
            search: search::Search::new(&shared, git),
            remote: remote::Remote::new(&shared, &settings),
            settings,
            shell: shell::Shell,
        }
    }
}
