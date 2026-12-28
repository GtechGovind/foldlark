//! What the app and the plugin `dialog-helper` say to each other.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The list has room for so many folders.
pub const MOST_FOLDERS: usize = 15;

#[derive(Serialize, Deserialize)]
pub enum DialogQuestion {
    /// Stand beside the Open and Save windows of other programs until this is cancelled.
    Watch(DialogWords),
    /// What the list shows from now on, best first. Asked for with [`DialogNews::Opened`].
    Folders(Vec<PathBuf>),
}

/// The texts of the plugin, in the language of the app.
#[derive(Clone, Serialize, Deserialize)]
pub struct DialogWords {
    /// On the button.
    pub button: String,
    /// In the list when there is no folder.
    pub empty: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DialogNews {
    /// An Open or Save window came to the front, so the list is needed soon.
    Opened,
    /// Said now and then, so that a plugin that hangs is noticed.
    Alive,
}
