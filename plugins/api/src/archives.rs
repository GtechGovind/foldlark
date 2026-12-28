//! What the app asks `plugins/archives`, and what it answers.
//!
//! Names inside an archive are parts joined with `/`, already cleaned by the plugin. An entry whose name could
//! lead out of the folder has a problem instead, and is never written.

use std::{fmt, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub enum Question {
    /// Sends all entries as parts.
    List { archive: PathBuf },
    /// Writes entries into `to`, an empty folder of our own. The caller removes it when this fails.
    Unpack {
        archive: PathBuf,
        /// Entries, with everything inside them. All when `None`.
        only: Option<Vec<String>>,
        /// This folder of the archive becomes `to` itself. Empty for the whole archive.
        inside: String,
        to: PathBuf,
        password: Option<Password>,
        /// The user knows that it becomes very large.
        allow_large: bool,
    },
    /// Reads everything and writes nothing.
    Test { archive: PathBuf, password: Option<Password> },
    /// Makes the new file `to`, or `to` with `.001`, `.002` and so on when it is cut into parts.
    Pack { items: Vec<Added>, to: PathBuf, how: How },
    /// Writes a changed copy of `archive` to the new file `to`.
    Change { archive: PathBuf, to: PathBuf, changes: Changes, password: Option<Password> },
}

/// Never shows itself in a log or an error.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Password(pub String);

impl fmt::Debug for Password {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        to.write_str("Password")
    }
}

/// Something that goes into an archive, under the name `to`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Added {
    pub from: Source,
    pub to: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    /// A file, or a folder with everything in it.
    Disk(PathBuf),
    EmptyFile,
    EmptyFolder,
}

/// What a changed archive no longer has, calls differently and has in addition. In this order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changes {
    pub remove: Vec<String>,
    pub rename: Vec<(String, String)>,
    pub add: Vec<Added>,
}

/// How a new archive is made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct How {
    pub format: Format,
    pub level: Level,
    /// Only for zip.
    pub password: Option<Password>,
    /// Bytes in each part.
    pub part_size: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    #[default]
    Zip,
    SevenZip,
    TarZst,
}

impl Format {
    pub fn ending(self) -> &'static str {
        match self {
            Self::Zip => ".zip",
            Self::SevenZip => ".7z",
            Self::TarZst => ".tar.zst",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Level {
    Fast,
    #[default]
    Normal,
    Small,
}

#[derive(Serialize, Deserialize)]
pub enum Part {
    Entries(Vec<Entry>),
    /// Also says that the plugin is still at work.
    Progress(Progress),
    /// Something that was not packed or unpacked, or that is damaged. The rest goes on.
    LeftOut {
        name: String,
        code: String,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub items_done: u64,
    pub items_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    /// `None` when only reading all of it would tell.
    pub size: Option<u64>,
    /// Seconds since 1970.
    pub modified: Option<i64>,
    /// Needs a password.
    pub locked: bool,
    /// Why it will not be written.
    pub problem: Option<String>,
}

/// The end of every answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Done {
    /// Files that were listed, written, read or packed.
    pub files: u64,
    pub bytes: u64,
    /// [`Question::Change`] works with this archive.
    pub can_change: bool,
}
