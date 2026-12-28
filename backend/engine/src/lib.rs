//! The one door between the window and everything else.
//!
//! Each area is one field of [`Engine`] and one file or folder here. Methods return at once,
//! and results arrive through the events of a [`Running`] job.

pub mod compare;
pub mod drives;
pub mod duplicates;
pub mod explorer;
pub mod files;
pub mod home;
mod index;
pub mod media;
mod newest;
pub mod operations;
pub mod organise;
mod running;
mod saved;
pub mod search;
mod session;
pub mod settings;
mod shared;
pub mod shell;
pub mod sync;
mod trees;

use std::{io, path::Path};

use backend_core::navigation::Place;
use files::OpenFolder;

pub use backend_system::shell::instance;
pub use running::{Cancel, Events, Running};
pub(crate) use shared::Shared;

/// Everything the window may ask for. Cheap to clone.
#[derive(Clone)]
pub struct Engine {
    pub drives: drives::Drives,
    pub files: files::Files,
    pub home: home::Home,
    pub media: media::Media,
    pub operations: operations::Operations,
    pub compare: compare::Compare,
    pub duplicates: duplicates::Duplicates,
    pub organise: organise::Organise,
    pub sync: sync::Sync,
    pub search: search::Search,
    pub settings: settings::SettingsStore,
    pub shell: shell::Shell,
}

impl Engine {
    /// `data` is the app's own folder. Nothing slow happens here: files open when first needed.
    pub fn new(data: &Path) -> Self {
        let shared = Shared::new(data);
        Self {
            drives: drives::Drives,
            files: files::Files,
            home: home::Home::new(&shared),
            media: media::Media::new(&shared),
            operations: operations::Operations::new(&shared),
            compare: compare::Compare,
            duplicates: duplicates::Duplicates,
            organise: organise::Organise::new(&shared),
            sync: sync::Sync::new(&shared),
            search: search::Search::new(&shared),
            settings: settings::SettingsStore::new(&shared),
            shell: shell::Shell,
        }
    }

    /// Opens a folder, the Recycle Bin or a list, and keeps sending rows until one of the two is dropped.
    pub fn open(&self, place: &Place, look: files::Look) -> io::Result<(Running<files::FolderEvent>, OpenFolder)> {
        match place {
            Place::List(list) => self.organise.open(*list, look, &self.search),
            _ => self.files.open(place, look),
        }
    }
}
