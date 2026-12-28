//! The one door between the window and everything else.
//!
//! Each area is one field of [`Engine`] and one file or folder here. Methods return at once,
//! and results arrive through the events of a [`Running`] job.

pub mod drives;
pub mod explorer;
pub mod files;
pub mod home;
mod index;
pub mod inspect;
pub mod media;
pub mod operations;
pub mod private;
pub mod properties;
mod running;
pub mod search;
pub mod security;
mod session;
pub mod settings;
mod shared;
pub mod shell;
pub mod versions;

use std::path::Path;

pub use backend_system::shell::instance;
pub use running::{Cancel, Events, Running};
pub(crate) use shared::Shared;

/// Everything the window may ask for. Cheap to clone.
#[derive(Clone)]
pub struct Engine {
    pub drives: drives::Drives,
    pub files: files::Files,
    pub home: home::Home,
    pub inspect: inspect::Inspect,
    pub media: media::Media,
    pub operations: operations::Operations,
    pub properties: properties::Properties,
    pub search: search::Search,
    pub security: security::Security,
    pub settings: settings::SettingsStore,
    pub shell: shell::Shell,
    pub versions: versions::Versions,
    /// This copy of the app remembers nothing after it ends.
    pub is_private: bool,
}

impl Engine {
    /// `data` is the app's own folder. Nothing slow happens here: files open when first needed.
    pub fn new(data: &Path) -> Self {
        Self::with(&Shared::new(data))
    }

    fn with(shared: &Shared) -> Self {
        Self {
            drives: drives::Drives,
            files: files::Files,
            home: home::Home::new(shared),
            inspect: inspect::Inspect,
            media: media::Media::new(shared),
            operations: operations::Operations::new(shared),
            properties: properties::Properties,
            search: search::Search::new(shared),
            security: security::Security,
            settings: settings::SettingsStore::new(shared),
            shell: shell::Shell,
            versions: versions::Versions,
            is_private: false,
        }
    }
}
