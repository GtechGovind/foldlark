//! The one door between the window and everything else.
//!
//! Each area is one field of [`Engine`] and one file or folder here. Methods return at once,
//! and results arrive through the events of a [`Running`] job.

mod answers;
pub mod archives;
pub mod compare;
pub mod dialogs;
pub mod drives;
pub mod duplicates;
pub mod explorer;
pub mod files;
pub mod git;
pub mod home;
pub mod hotkey;
mod index;
mod inside;
pub mod inspect;
mod marked;
pub mod media;
pub mod menus;
mod names;
mod newest;
pub mod operations;
pub mod organise;
pub mod private;
pub mod properties;
pub mod remote;
mod running;
mod saved;
pub mod search;
pub mod security;
mod session;
pub mod settings;
mod shared;
pub mod sharing;
pub mod shell;
pub mod sync;
mod text_index;
mod text_session;
mod trees;
mod unignored;
pub mod updates;
pub mod versions;
pub mod views;

use std::{io, path::Path};

use backend_core::navigation::Place;
use files::OpenFolder;

pub use backend_system::shell::instance;
pub use running::{Cancel, Events, Running};
pub(crate) use shared::Shared;

/// Everything the window may ask for. Cheap to clone.
#[derive(Clone)]
pub struct Engine {
    pub compare: compare::Compare,
    pub dialogs: dialogs::Dialogs,
    pub drives: drives::Drives,
    pub duplicates: duplicates::Duplicates,
    pub files: files::Files,
    pub git: git::Git,
    pub home: home::Home,
    pub inspect: inspect::Inspect,
    pub media: media::Media,
    pub menus: menus::Menus,
    pub operations: operations::Operations,
    pub organise: organise::Organise,
    pub properties: properties::Properties,
    pub remote: remote::Remote,
    pub search: search::Search,
    pub security: security::Security,
    pub settings: settings::SettingsStore,
    pub sharing: sharing::Sharing,
    pub shell: shell::Shell,
    pub sync: sync::Sync,
    pub updates: updates::Updates,
    pub versions: versions::Versions,
    /// This copy of the app remembers nothing after it ends.
    pub is_private: bool,
    pub views: views::Views,
}

impl Engine {
    /// `data` is the app's own folder. Nothing slow happens here: files open when first needed.
    pub fn new(data: &Path) -> Self {
        Self::with(&Shared::new(data))
    }

    fn with(shared: &Shared) -> Self {
        let archives = archives::Archives::new(&shared.data);
        let git = git::Git::new(&shared.data);
        let settings = settings::SettingsStore::new(shared);
        let home = home::Home::new(shared);
        Self {
            compare: compare::Compare,
            dialogs: dialogs::Dialogs::new(shared, &home),
            drives: drives::Drives::new(&archives),
            duplicates: duplicates::Duplicates,
            files: files::Files::new(&archives),
            git: git.clone(),
            home,
            inspect: inspect::Inspect,
            media: media::Media::new(shared, &archives),
            menus: menus::Menus::new(shared, &settings),
            operations: operations::Operations::new(shared, &archives),
            organise: organise::Organise::new(shared),
            properties: properties::Properties,
            remote: remote::Remote::new(shared, &settings),
            search: search::Search::new(shared, git),
            security: security::Security,
            sharing: sharing::Sharing::new(shared),
            sync: sync::Sync::new(shared),
            shell: shell::Shell,
            updates: updates::Updates::new(shared),
            versions: versions::Versions,
            is_private: false,
            views: views::Views::new(shared, &settings),
            settings,
        }
    }

    /// Opens a folder, the Recycle Bin or a list, and keeps sending rows until one of the two is dropped.
    /// Each opens with the view it was left with, and `look` only says which items are shown.
    pub fn open(&self, place: &Place, look: files::Look) -> io::Result<(Running<files::FolderEvent>, OpenFolder)> {
        let views = Some(self.views.clone());
        match place {
            Place::List(list) => self.organise.open(list.clone(), look, views, &self.files, &self.search),
            _ => self.files.open(place, look, views),
        }
    }
}
