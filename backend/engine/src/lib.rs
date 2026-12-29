//! The one door between the window and everything else.
//!
//! Each area is one field of [`Engine`] and one file or folder here. Methods return at once,
//! and results arrive through the events of a [`Running`] job.

mod answers;
pub mod archives;
pub mod bitlocker;
pub mod burning;
pub mod cameras;
pub mod checksums;
pub mod cloud;
pub mod compare;
pub mod connections;
pub mod diagnostics;
pub mod dialogs;
pub mod drive_tools;
pub mod drives;
pub mod duplicates;
pub mod ease;
pub mod eject;
pub mod explorer;
pub mod explorer_import;
pub mod extensions;
mod far;
pub mod files;
pub mod git;
pub mod home;
pub mod hotkey;
mod index;
mod inside;
pub mod inspect;
pub mod last_session;
pub mod leftovers;
mod marked;
pub mod media;
pub mod menus;
mod names;
pub mod network;
mod newest;
pub mod operations;
pub mod organise;
mod own;
mod path_text;
pub mod photos;
pub mod places;
pub mod portable;
mod present;
pub mod private;
pub mod properties;
pub mod remote;
pub mod rules;
mod running;
mod saved;
pub mod scripts;
pub mod search;
pub mod security;
mod session;
pub mod settings;
mod shared;
pub mod sharing;
pub mod shelf;
pub mod shell;
pub mod sizes;
pub mod space;
pub mod sums;
pub mod sync;
pub mod taskbar;
pub mod terminal;
mod text_index;
mod text_session;
pub mod themes;
pub mod touch;
mod trees;
mod unignored;
pub mod updates;
pub mod versions;
pub mod views;
mod windows_places;
pub mod workspaces;

use std::{io, path::Path};

use backend_core::navigation::Place;

pub use backend_system::shell::instance;
use files::OpenFolder;
pub use running::{Cancel, Events, Running};
pub(crate) use shared::Shared;

/// Everything the window may ask for. Cheap to clone.
#[derive(Clone)]
pub struct Engine {
    archives: archives::Archives,
    pub cameras: cameras::Cameras,
    pub cloud: cloud::Cloud,
    pub compare: compare::Compare,
    pub connections: connections::Connections,
    pub diagnostics: diagnostics::Diagnostics,
    pub dialogs: dialogs::Dialogs,
    pub drives: drives::Drives,
    pub duplicates: duplicates::Duplicates,
    pub extensions: extensions::Extensions,
    pub files: files::Files,
    pub git: git::Git,
    pub home: home::Home,
    pub inspect: inspect::Inspect,
    /// This copy of the app remembers nothing after it ends.
    pub is_private: bool,
    pub last_session: last_session::LastSession,
    pub media: media::Media,
    pub network: network::Network,
    pub menus: menus::Menus,
    pub operations: operations::Operations,
    pub organise: organise::Organise,
    pub photos: photos::Photos,
    pub places: places::Places,
    pub properties: properties::Properties,
    pub remote: remote::Remote,
    pub rules: rules::Rules,
    pub scripts: scripts::Scripts,
    pub search: search::Search,
    pub security: security::Security,
    pub settings: settings::SettingsStore,
    shared: Shared,
    pub sharing: sharing::Sharing,
    pub shell: shell::Shell,
    pub sync: sync::Sync,
    pub themes: themes::Themes,
    pub updates: updates::Updates,
    pub versions: versions::Versions,
    pub views: views::Views,
    pub workspaces: workspaces::Workspaces,
}

impl Engine {
    /// `data` is the app's own folder. Nothing slow happens here: files open when first needed.
    pub fn new(data: &Path) -> Self {
        Self::with(&Shared::new(data))
    }

    fn with(shared: &Shared) -> Self {
        let archives = archives::Archives::new(shared);
        let git = git::Git::new(&shared.data);
        let settings = settings::SettingsStore::new(shared);
        let extensions = extensions::Extensions::new(shared, &archives, &settings);
        let search = search::Search::new(shared, git.clone());
        let home = home::Home::new(shared);
        let files = files::Files::new(&search, &archives);
        let operations = operations::Operations::new(shared, &archives);
        Self {
            cameras: cameras::Cameras,
            diagnostics: diagnostics::Diagnostics::new(shared),
            cloud: cloud::Cloud,
            compare: compare::Compare,
            connections: connections::Connections::new(shared),
            dialogs: dialogs::Dialogs::new(shared, &home),
            drives: drives::Drives::new(&archives),
            duplicates: duplicates::Duplicates,
            extensions: extensions.clone(),
            photos: photos::Photos::new(shared, &files),
            files,
            git,
            home,
            inspect: inspect::Inspect,
            last_session: last_session::LastSession::new(shared),
            media: media::Media::new(shared, &archives, &extensions),
            menus: menus::Menus::new(shared, &settings),
            network: network::Network,
            rules: rules::Rules::new(&operations),
            operations,
            organise: organise::Organise::new(shared),
            places: places::Places::new(shared, &archives),
            properties: properties::Properties,
            remote: remote::Remote::new(shared, &settings),
            scripts: scripts::Scripts::new(shared, &archives),
            search,
            security: security::Security,
            sharing: sharing::Sharing::new(shared, &settings),
            sync: sync::Sync::new(shared),
            shell: shell::Shell,
            themes: themes::Themes::new(shared),
            shared: shared.clone(),
            updates: updates::Updates::new(shared),
            versions: versions::Versions,
            is_private: false,
            views: views::Views::new(shared, &settings),
            workspaces: workspaces::Workspaces::new(shared),
            archives,
            settings,
        }
    }

    /// Opens a folder, the Recycle Bin, a list or the photos, and keeps sending rows until one of the two is dropped.
    /// Each opens with the view it was left with, and `look` only says which items are shown.
    pub fn open(&self, place: &Place, look: files::Look) -> io::Result<(Running<files::FolderEvent>, OpenFolder)> {
        let views = Some(self.views.clone());
        match place {
            Place::List(list) => self.organise.open(list.clone(), look, views, &self.files, &self.search),
            Place::Photos => self.photos.open(self.photos.folders(&self.settings), look),
            _ => self.files.open(place, look, views),
        }
    }

    /// Whether no other copy uses the same data. Looks at the disk, so only for the start.
    pub fn is_alone(&self) -> bool {
        self.shared.when_alone(|| ()).is_some()
    }

    /// Removes what earlier copies left behind. Takes a while, so give it a thread.
    pub fn clean_up(&self) {
        self.archives.clean_up();
    }

    /// Removes the files that were taken out of archives with a password. One that a program has open goes at the
    /// next start.
    pub fn lock_archives(&self) {
        self.archives.lock_up();
    }

    /// Lets go of the database and of what was unlocked, for the end of the app.
    pub fn close(&self) {
        self.lock_archives();
        self.shared.close();
    }
}

#[cfg(test)]
#[path = "../../../tests/shared/free_folder.rs"]
mod free_folder;
