//! The one door between the window and everything else.
//!
//! Each area is one field of [`Engine`] and one file or folder here. Methods return at once,
//! and results arrive through the events of a [`Running`] job.

pub mod dialogs;
pub mod drives;
pub mod explorer;
pub mod files;
pub mod home;
pub mod hotkey;
mod index;
pub mod media;
pub mod operations;
mod running;
pub mod search;
mod session;
pub mod settings;
mod shared;
pub mod shell;
pub mod updates;

use std::path::Path;

pub use backend_system::shell::instance;
pub use running::{Cancel, Events, Running};
pub(crate) use shared::Shared;

/// Everything the window may ask for. Cheap to clone.
#[derive(Clone)]
pub struct Engine {
    pub dialogs: dialogs::Dialogs,
    pub drives: drives::Drives,
    pub files: files::Files,
    pub home: home::Home,
    pub media: media::Media,
    pub operations: operations::Operations,
    pub search: search::Search,
    pub settings: settings::SettingsStore,
    pub shell: shell::Shell,
    pub updates: updates::Updates,
}

impl Engine {
    /// `data` is the app's own folder. Nothing slow happens here: files open when first needed.
    pub fn new(data: &Path) -> Self {
        let shared = Shared::new(data);
        let home = home::Home::new(&shared);
        Self {
            dialogs: dialogs::Dialogs::new(&shared, &home),
            drives: drives::Drives,
            files: files::Files,
            home,
            media: media::Media::new(&shared),
            operations: operations::Operations::new(&shared),
            search: search::Search::new(&shared),
            settings: settings::SettingsStore::new(&shared),
            shell: shell::Shell,
            updates: updates::Updates::new(&shared),
        }
    }
}
