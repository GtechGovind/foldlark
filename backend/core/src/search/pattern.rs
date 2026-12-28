//! Names typed with wildcards, such as `*.pdf`, or as a regular expression.

use regex::bytes::{Regex, RegexBuilder};

use crate::items::from_wildcards;

/// Every name of the PC may be compared, so a pattern has to stay small. The time for one name grows with its size,
/// and never faster than that.
const LARGEST: usize = 128 * 1024;

/// What the whole name must look like.
#[derive(Clone, Debug)]
pub struct Pattern {
    typed: String,
    regex: Regex,
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        self.typed == other.typed
    }
}

impl Eq for Pattern {}

impl Pattern {
    /// `*` stands for any letters and `?` for one.
    pub fn wildcards(typed: &str) -> Option<Self> {
        Self::regex(&from_wildcards(typed))
    }

    /// `None` when it is not complete, or too large.
    pub fn regex(typed: &str) -> Option<Self> {
        let regex = RegexBuilder::new(typed)
            .case_insensitive(true)
            .dot_matches_new_line(true)
            .size_limit(LARGEST)
            .dfa_size_limit(4 * LARGEST)
            .build();
        Some(Self { typed: typed.into(), regex: regex.ok()? })
    }

    pub fn fits(&self, name: &[u8]) -> bool {
        self.regex.is_match(name)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/search/pattern.rs"]
mod tests;
