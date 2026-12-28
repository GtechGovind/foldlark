//! What the app asks `plugins/git`, and what it answers.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub enum Question {
    /// How the items directly inside `folder` differ from the last commit. Sends [`Part`]s: the branch, then the
    /// files, then the folders one by one, because these need a look at everything inside.
    Status { folder: PathBuf },
    /// Which of these files and folders Git ignores.
    Ignored { paths: Vec<PathBuf> },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Part {
    Head(Head),
    /// Items by name. One without a state is as in the last commit.
    States(Vec<(String, State)>),
    /// All files are looked at. Only folders may still follow.
    FilesDone,
    /// Nothing new, but the plugin is at work.
    Busy,
}

/// The repository around the folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Head {
    /// `None` when a single commit is checked out instead.
    pub branch: Option<String>,
    /// The start of its name. `None` before the first commit.
    pub commit: Option<String>,
    /// Where Git keeps its own files. A change there may change every state.
    pub kept_in: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum State {
    Ignored,
    /// Chosen for the next commit.
    Staged,
    /// Git does not know it yet.
    New,
    Changed,
    /// Two versions that somebody has to join by hand.
    Conflict,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Answer {
    Status {
        /// Files that the last commit has directly in this folder, and the disk has not.
        gone: u32,
    },
    /// In the order of the question.
    Ignored(Vec<bool>),
}

/// The plugin's own code when the folder belongs to no repository.
pub const NO_REPOSITORY: &str = "no_repository";
