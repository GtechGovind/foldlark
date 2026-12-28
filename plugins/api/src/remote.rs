//! What the app asks `plugins/remote`, and what it answers.
//!
//! Paths on a server begin at its top, have `/` between names and none at their ends, and every name is as
//! `backend_core::navigation::to_name` gives it. The empty path is the top itself.

use std::{path::PathBuf, time::SystemTime};

use backend_core::{items::ItemKind, settings::Server};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub enum Question {
    /// Signs in and says which folder to open.
    Connect(Server),
    /// Sends [`Part::Items`].
    List {
        server: Server,
        folder: String,
    },
    Look {
        server: Server,
        path: String,
    },
    /// Everything inside too.
    Count {
        server: Server,
        paths: Vec<String>,
    },
    /// Does all of `steps`, one after the other. One that fails does not stop the others.
    Work {
        servers: Vec<Server>,
        steps: Vec<Step>,
    },
}

/// Where something is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum End {
    Here(PathBuf),
    /// `server` is a position in the list of the question.
    There {
        server: usize,
        path: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    /// A file, or a folder with everything inside. With `moving`, the original goes away once the copy is complete.
    /// Nothing is replaced without `replace`.
    Copy { from: End, to: End, replace: bool, moving: bool },
    New {
        server: usize,
        path: String,
        #[serde(with = "Kind")]
        kind: ItemKind,
    },
    /// For good, with everything inside.
    Delete { server: usize, path: String },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Part {
    Items(Vec<Entry>),
    Progress(Progress),
    /// How the step at this position ended. The error is a short fixed code.
    Ended(usize, Result<(), String>),
    /// Nothing new, but the plugin is at work.
    Busy,
}

/// Items count everything inside folders too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub items_done: u64,
    pub items_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Answer {
    Connected {
        /// The folder to open.
        folder: String,
    },
    Done,
    /// `None` when nothing is there.
    Look(Option<Entry>),
    Count {
        items: u64,
        bytes: u64,
    },
    /// The server is not the one that `Server::identity` names, or the user has not said yes to any.
    Identity {
        shown: String,
    },
}

/// One item on a server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    #[serde(with = "Kind")]
    pub kind: ItemKind,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// It only points to another place. `kind` says what is there.
    pub is_link: bool,
    /// Who may do what, as Linux has it.
    pub mode: Option<u32>,
}

/// For `serde`, which `backend_core::items` does not need.
#[derive(Serialize, Deserialize)]
#[serde(remote = "ItemKind")]
enum Kind {
    Folder,
    File,
}

/// Codes that the app has an answer to. Others are only told.
pub mod codes {
    /// The credential store has nothing for this server.
    pub const NEEDS_PASSWORD: &str = "needs_password";
    pub const WRONG_PASSWORD: &str = "wrong_password";
    /// The certificate of the server is wrong, so nothing was sent.
    pub const NOT_TRUSTED: &str = "not_trusted";
    /// The connection could not be made or was cut off.
    pub const GONE: &str = "connection_lost";
    pub const NO_SSH: &str = "no_ssh";

    /// Every code that the plugin has beside those of files on this PC.
    pub const ALL: [&str; 37] = [
        NEEDS_PASSWORD,
        WRONG_PASSWORD,
        NOT_TRUSTED,
        GONE,
        NO_SSH,
        "access_denied",
        "already_exists",
        "archived",
        "bad_address",
        "bad_name",
        "cancelled",
        "changed_meanwhile",
        "disk_full",
        "folder_changed",
        "identity_changed",
        "in_use",
        "into_itself",
        "key_refused",
        "link_left_out",
        "moved",
        "no_key_file",
        "no_sftp",
        "not_found",
        "not_supported",
        "only_in_buckets",
        "other_protocol",
        "proxy",
        "refused",
        "too_many",
        "too_old",
        "unknown_host",
        "unknown_identity",
        "wrong_clock",
        "wrong_region",
        "drive_gone",
        "path_too_long",
        "read_only_drive",
    ];

    /// The same code as a fixed text. One that we do not know is "failed", because a plugin could say anything.
    pub fn known(code: &str) -> &'static str {
        ALL.iter().find(|own| **own == code).copied().unwrap_or("failed")
    }

    /// Whether every other item on this server would end the same way.
    pub fn is_about_server(code: &str) -> bool {
        let codes = [
            NEEDS_PASSWORD,
            WRONG_PASSWORD,
            NOT_TRUSTED,
            GONE,
            NO_SSH,
            "bad_address",
            "identity_changed",
            "key_refused",
            "no_key_file",
            "no_sftp",
            "other_protocol",
            "proxy",
            "refused",
            "too_old",
            "unknown_host",
            "unknown_identity",
            "wrong_clock",
            "wrong_region",
        ];
        codes.contains(&code)
    }
}
