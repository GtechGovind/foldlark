//! Looking inside files: what is looked for, and what the app and `plugins/text-index` say to each other.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{small_letter, typed::TEXT};

/// What a file must hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inside {
    /// Every one of them, in any order. Several words in quotes count as one. Empty until the first letter.
    Words(Vec<String>),
    /// A regular expression.
    Pattern(String),
}

impl Inside {
    pub(super) fn parse(mark: &str, typed: &str) -> Self {
        if mark != TEXT {
            return Self::Pattern(typed.into());
        }
        let quoted = |(at, part): (usize, &str)| -> Vec<String> {
            let part = part.trim();
            match at % 2 {
                1 if !part.is_empty() => vec![part.into()],
                1 => Vec::new(),
                _ => part.split_whitespace().map(String::from).collect(),
            }
        };
        Self::Words(typed.split('"').enumerate().flat_map(quoted).collect())
    }

    /// Nothing was typed yet.
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Words(words) => words.is_empty(),
            Self::Pattern(pattern) => pattern.is_empty(),
        }
    }
}

/// Whether `path` is `folder` or somewhere below it. Capitals make no difference to Windows.
pub fn is_within(path: &Path, folder: &Path) -> bool {
    let mut parts = path.components();
    folder.components().all(|own| {
        parts.next().is_some_and(|part| {
            let (part, own) = (part.as_os_str(), own.as_os_str());
            part == own
                || part.to_string_lossy().chars().map(small_letter).eq(own.to_string_lossy().chars().map(small_letter))
        })
    })
}

/// What the app asks the plugin.
#[derive(Debug, Serialize, Deserialize)]
pub enum TextAsk {
    /// Answered with many [`TextPart`] and then [`TextDone`].
    Find(Find),
    /// Brings the index in line with the disk. Answered with many [`BuildPart`] and then [`BuildDone`].
    Build(Build),
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Find {
    /// The whole text of the search box, so both sides read it in the same way.
    pub typed: String,
    /// What the clock of the user adds to world time, in seconds.
    pub clock: i64,
    /// Looked through in this order.
    pub places: Vec<PathBuf>,
    /// Folders below them too.
    pub below: bool,
    /// Whether the index may be asked.
    pub index: bool,
    /// Folders whose files are all in the index, so only the index is asked about them.
    pub known: Vec<PathBuf>,
    /// What changed in those folders since.
    pub changed: Vec<Touched>,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum TextPart {
    Hits(Vec<Hit>),
    /// How many files were read or passed over so far. Also says that the work goes on.
    Progress(Looked),
}

/// A file that has what was looked for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    pub path: PathBuf,
    pub size: u64,
    /// Seconds since 1970. Zero when unknown.
    pub modified: u32,
    pub hidden: bool,
    pub system: bool,
    pub rank: u64,
    pub line: MatchLine,
}

/// Where it was found.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchLine {
    /// Counted from 1. `None` in documents and details, which have no lines.
    pub number: Option<u32>,
    /// The line, or the part of a long one around the match.
    pub text: String,
    /// The parts of `text` that match, as bytes from and to.
    pub marks: Vec<(usize, usize)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Looked {
    pub read: u64,
    /// Too large, not text, only in the cloud, or closed to us.
    pub skipped: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TextDone {
    pub looked: Looked,
    /// There are more results than anyone reads, so the rest was left out.
    pub is_cut: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Build {
    /// The folders the user chose. Everything else leaves the index.
    pub folders: Vec<PathBuf>,
    /// What changed since the last time. `None` compares everything.
    pub changed: Option<Vec<Touched>>,
}

/// One file or folder that changed.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Touched {
    pub path: PathBuf,
    /// It came, went or has a new name. Otherwise only its own content changed.
    pub moved: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BuildPart {
    /// Files whose text can be found.
    pub files: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BuildDone {
    pub files: u64,
    /// Why it stopped before the end. Ask again later.
    pub waits_for: Option<WaitsFor>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WaitsFor {
    /// The PC runs on battery.
    Power,
    /// Other programs need the processor.
    Quiet,
}

#[cfg(test)]
#[path = "../../tests/unit/search/inside.rs"]
mod tests;
