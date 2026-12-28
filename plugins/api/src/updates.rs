//! What the app asks the plugin `updater`. The plugin only fetches: the app itself checks who signed what arrives.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Files that a release may have, by name. Any other sign in a name is refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateQuestion {
    /// Reads a small file of the newest release.
    Look { file: String },
    /// Saves a file of the release `version` at `to`. It must have exactly `bytes`, or nothing stays.
    /// Each part of the answer is how many bytes are there.
    Download { version: String, file: String, bytes: u64, to: PathBuf },
}

/// The text of the small file, or nothing after a download.
pub type UpdateAnswer = String;
