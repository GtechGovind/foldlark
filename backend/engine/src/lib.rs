//! The one door between the window and everything else.
//!
//! Each area is one field of [`Engine`] and one file or folder here. Methods return at once,
//! and results arrive through the events of a [`Running`] job.

pub mod diagnostics;
pub mod drives;
pub mod ease;
pub mod explorer;
pub mod explorer_import;
pub mod files;
pub mod home;
mod index;
pub mod media;
pub mod operations;
mod running;
pub mod search;
mod session;
pub mod settings;
mod shared;
pub mod shell;
pub mod sums;
pub mod taskbar;
pub mod themes;

use std::path::Path;

pub use backend_system::shell::instance;
pub use running::{Cancel, Events, Running};
pub(crate) use shared::Shared;

/// Everything the window may ask for. Cheap to clone.
#[derive(Clone)]
pub struct Engine {
    pub diagnostics: diagnostics::Diagnostics,
    pub drives: drives::Drives,
    pub files: files::Files,
    pub home: home::Home,
    pub media: media::Media,
    pub operations: operations::Operations,
    pub search: search::Search,
    pub settings: settings::SettingsStore,
    pub shell: shell::Shell,
    pub themes: themes::Themes,
}

impl Engine {
    /// `data` is the app's own folder. Nothing slow happens here: files open when first needed.
    pub fn new(data: &Path) -> Self {
        let shared = Shared::new(data);
        Self {
            diagnostics: diagnostics::Diagnostics::new(&shared),
            drives: drives::Drives,
            files: files::Files,
            home: home::Home::new(&shared),
            media: media::Media::new(&shared),
            operations: operations::Operations::new(&shared),
            search: search::Search::new(&shared),
            settings: settings::SettingsStore::new(&shared),
            shell: shell::Shell,
            themes: themes::Themes::new(&shared),
        }
    }
}
