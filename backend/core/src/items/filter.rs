//! The filter bar: which rows of a sorted folder stay on screen.

use super::Item;
use crate::logs::{Job, events};
use regex::{Regex, RegexBuilder};

/// Which normally unseen items are shown.
///
/// Items that are both hidden and system follow `system` alone. Items that are only system
/// always show, as in File Explorer, because Windows marks folders with their own icon that way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Show {
    pub hidden: bool,
    pub system: bool,
}

impl Show {
    fn allows(self, item: &Item) -> bool {
        match (item.hidden, item.system) {
            (false, _) => true,
            (true, false) => self.hidden,
            (true, true) => self.system,
        }
    }
}

/// Text typed in the filter bar, ready to compare with names. Capital letters do not matter.
///
/// A name must fit every rule. No rules let everything through.
#[derive(Clone, Debug, Default)]
pub struct Filter(Vec<Rule>);

#[derive(Clone, Debug)]
enum Rule {
    /// A word of plain English letters and signs, never empty. A regex took more than twice as long.
    Word(String),
    /// A word in any other script, wildcards, or a regex the user wrote.
    Pattern(Regex),
}

impl Rule {
    fn new(regex: &str) -> Result<Self, FilterError> {
        let regex = RegexBuilder::new(regex)
            .case_insensitive(true)
            .dot_matches_new_line(true)
            .size_limit(LARGEST_REGEX)
            .build();
        regex.map(Self::Pattern).map_err(|_| FilterError::BadRegex)
    }

    fn word(word: &str) -> Result<Self, FilterError> {
        if word.is_ascii() { Ok(Self::Word(word.into())) } else { Self::new(&regex::escape(word)) }
    }

    fn fits(&self, name: &str) -> bool {
        match self {
            Self::Word(word) => has_word(name.as_bytes(), word.as_bytes()),
            Self::Pattern(regex) => regex.is_match(name),
        }
    }
}

/// Bytes are enough here, because the parts of other letters never look like a plain one.
fn has_word(name: &[u8], word: &[u8]) -> bool {
    let (small, capital) = (word[0].to_ascii_lowercase(), word[0].to_ascii_uppercase());
    name.windows(word.len()).any(|part| (part[0] == small || part[0] == capital) && part.eq_ignore_ascii_case(word))
}

/// Why filter text cannot be used yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterError {
    /// Not finished or not valid. Keep the last result and show a hint.
    BadRegex,
}

impl FilterError {
    /// A short fixed reason for logs and for choosing the hint.
    pub fn code(&self) -> &'static str {
        match self {
            Self::BadRegex => "bad_regex",
        }
    }
}

/// What a filter leaves on screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filtered {
    /// Positions in the item list, in the order they were sorted.
    pub visible: Vec<usize>,
    /// Items the text hides, for the status bar. Hidden and system files are not counted.
    pub filtered_out: usize,
}

/// A regex that needs more memory than this would also be too slow while typing.
const LARGEST_REGEX: usize = 1024 * 1024;
/// Items compared between two looks at `stopped`.
const STEP: usize = 4096;

impl Filter {
    /// Reads plain words, wildcards such as `*.jpg`, or a regex written `/like this/`.
    pub fn new(text: &str) -> Result<Self, FilterError> {
        let text = text.trim();
        if let Some(regex) = text.strip_prefix('/') {
            // No file name has a slash, so text that starts with one is always meant as a regex.
            let regex = regex.strip_suffix('/').ok_or(FilterError::BadRegex)?;
            return Ok(Self(vec![Rule::new(regex)?]));
        }
        if text.contains(['*', '?']) {
            return Ok(Self(vec![Rule::new(&from_wildcards(text))?]));
        }
        text.split_whitespace().map(Rule::word).collect::<Result<_, _>>().map(Self)
    }

    /// Whether a name fits every rule.
    pub fn fits(&self, name: &str) -> bool {
        self.0.iter().all(|rule| rule.fits(name))
    }

    /// Goes through `sorted` and keeps the rows to draw. `None` when stopped.
    pub fn apply(&self, items: &[Item], sorted: &[usize], show: Show, stopped: &dyn Fn() -> bool) -> Option<Filtered> {
        let job = Job::start(events::FILTER_APPLY);
        let mut visible = Vec::with_capacity(sorted.len());
        let mut filtered_out = 0;
        for step in sorted.chunks(STEP) {
            if stopped() {
                return None;
            }
            for &position in step {
                let item = &items[position];
                if !show.allows(item) {
                    continue;
                }
                if self.fits(&item.name) {
                    visible.push(position);
                } else {
                    filtered_out += 1;
                }
            }
        }
        job.done(Some(visible.len() as u64));
        Some(Filtered { visible, filtered_out })
    }
}

/// The regex for a whole name such as `*.jpg`.
pub fn from_wildcards(text: &str) -> String {
    // On Windows "*.*" has always meant every file, also those without a dot.
    if text == "*.*" {
        return String::new();
    }
    let regex = regex::escape(text).replace(r"\*", ".*").replace(r"\?", ".");
    let regex = format!("^{regex}$");
    // "*.jpg" only has to look at the end. That took 5 ms instead of 13 for 100,000 names.
    let regex = regex.strip_prefix("^.*").unwrap_or(&regex);
    regex.strip_suffix(".*$").unwrap_or(regex).into()
}

#[cfg(test)]
#[path = "../../tests/unit/items/filter.rs"]
mod tests;
