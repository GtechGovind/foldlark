//! The one door between the window and everything else.
//!
//! Each area is one field of [`Engine`] and one file or folder here. Methods return at once,
//! and results arrive through the events of a [`Running`] job.

pub mod bitlocker;
pub mod cloud;
pub mod drive_tools;
pub mod drives;
pub mod eject;
pub mod explorer;
mod far;
pub mod files;
pub mod home;
mod index;
pub mod leftovers;
pub mod media;
pub mod network;
pub mod operations;
pub mod places;
mod running;
pub mod search;
mod session;
pub mod settings;
mod shared;
pub mod shelf;
pub mod shell;
pub mod sizes;
pub mod space;

use std::path::Path;

pub use backend_system::shell::instance;
pub use running::{Cancel, Events, Running};
pub(crate) use shared::Shared;

/// Everything the window may ask for. Cheap to clone.
#[derive(Clone)]
pub struct Engine {
    pub cloud: cloud::Cloud,
    pub drives: drives::Drives,
    pub files: files::Files,
    pub home: home::Home,
    pub media: media::Media,
    pub network: network::Network,
    pub operations: operations::Operations,
    pub places: places::Places,
    pub search: search::Search,
    pub settings: settings::SettingsStore,
    pub shell: shell::Shell,
}

impl Engine {
    /// `data` is the app's own folder. Nothing slow happens here: files open when first needed.
    pub fn new(data: &Path) -> Self {
        let shared = Shared::new(data);
        let search = search::Search::new(&shared);
        Self {
            cloud: cloud::Cloud,
            drives: drives::Drives,
            files: files::Files::new(&search),
            home: home::Home::new(&shared),
            media: media::Media::new(&shared),
            network: network::Network,
            operations: operations::Operations::new(&shared),
            places: places::Places,
            search,
            settings: settings::SettingsStore::new(&shared),
            shell: shell::Shell,
        }
    }
}
