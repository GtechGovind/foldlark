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
        // On Windows "*.*" has always meant every file, also those without a dot.
        if text == "*.*" {
            return Ok(Self::default());
        }
        if text.contains(['*', '?']) {
            let regex = regex::escape(text).replace(r"\*", ".*").replace(r"\?", ".");
            let regex = format!("^{regex}$");
            // "*.jpg" only has to look at the end. That took 5 ms instead of 13 for 100,000 names.
            let regex = regex.strip_prefix("^.*").unwrap_or(&regex);
            return Ok(Self(vec![Rule::new(regex.strip_suffix(".*$").unwrap_or(regex))?]));
        }
        text.split_whitespace().map(Rule::word).collect::<Result<_, _>>().map(Self)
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
                if self.0.iter().all(|rule| rule.fits(&item.name)) {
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

#[cfg(test)]
mod tests {
    use super::super::names::tests::{file, folder};
    use super::*;

    fn left<'a>(text: &str, items: &'a [Item]) -> Vec<&'a str> {
        let sorted: Vec<usize> = (0..items.len()).collect();
        let filtered = Filter::new(text).unwrap().apply(items, &sorted, Show::default(), &|| false).unwrap();
        assert_eq!(filtered.visible.len() + filtered.filtered_out, items.len());
        filtered.visible.into_iter().map(|row| items[row].name.as_str()).collect()
    }

    #[test]
    fn words_wildcards_and_regex_all_work() {
        let items = [folder("Holiday 2024"), file("holiday-01.JPG"), file("notes+(1).txt"), file("ÉTÉ.jpg")];
        for (text, names) in [
            ("", &["Holiday 2024", "holiday-01.JPG", "notes+(1).txt", "ÉTÉ.jpg"][..]),
            ("  ", &["Holiday 2024", "holiday-01.JPG", "notes+(1).txt", "ÉTÉ.jpg"]),
            ("*.*", &["Holiday 2024", "holiday-01.JPG", "notes+(1).txt", "ÉTÉ.jpg"]),
            ("HOLI", &["Holiday 2024", "holiday-01.JPG"]),
            ("jpg day", &["holiday-01.JPG"]),
            ("+(", &["notes+(1).txt"]),
            ("été", &["ÉTÉ.jpg"]),
            ("*.jpg", &["holiday-01.JPG", "ÉTÉ.jpg"]),
            ("???.jpg", &["ÉTÉ.jpg"]),
            ("*+(?).*", &["notes+(1).txt"]),
            ("*day*", &["Holiday 2024", "holiday-01.JPG"]),
            ("*", &["Holiday 2024", "holiday-01.JPG", "notes+(1).txt", "ÉTÉ.jpg"]),
            ("holiday*", &["Holiday 2024", "holiday-01.JPG"]),
            ("*.jp", &[]),
            (r"/\d{2}\.jpg$/", &["holiday-01.JPG"]),
            (r"/^é/", &["ÉTÉ.jpg"]),
            ("//", &["Holiday 2024", "holiday-01.JPG", "notes+(1).txt", "ÉTÉ.jpg"]),
        ] {
            assert_eq!(left(text, &items), names, "{text}");
        }
    }

    #[test]
    fn a_half_typed_regex_is_a_value_the_caller_can_ignore() {
        for text in ["/", "/a", "/(a", "/(a/", "/[/", "/a{99999}{99999}/"] {
            let error = Filter::new(text).unwrap_err();
            assert_eq!(error.code(), "bad_regex", "{text}");
        }
    }

    #[test]
    fn hidden_and_system_items_have_their_own_switch() {
        let items = [
            file("plain"),
            Item { hidden: true, ..file("hidden") },
            Item { hidden: true, system: true, ..file("protected") },
            Item { system: true, ..folder("own icon") },
        ];
        let shown = |hidden, system| {
            let filtered = Filter::default().apply(&items, &[0, 1, 2, 3], Show { hidden, system }, &|| false).unwrap();
            assert_eq!(filtered.filtered_out, 0);
            filtered.visible
        };
        assert_eq!(shown(false, false), [0, 3]);
        assert_eq!(shown(true, false), [0, 1, 3]);
        assert_eq!(shown(false, true), [0, 2, 3]);
        assert_eq!(shown(true, true), [0, 1, 2, 3]);
    }

    #[test]
    fn the_sorted_order_is_kept_and_work_can_be_stopped() {
        let items = [file("b1"), file("x"), file("b2")];
        let filter = Filter::new("b").unwrap();
        let filtered = filter.apply(&items, &[2, 1, 0], Show::default(), &|| false).unwrap();
        assert_eq!(filtered, Filtered { visible: vec![2, 0], filtered_out: 1 });
        assert_eq!(filter.apply(&items, &[2, 1, 0], Show::default(), &|| true), None);
    }
}
