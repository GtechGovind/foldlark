//! What was typed, and how well a name matches it.

use std::path::Path;

use super::{
    Detail, Filter, Inside, Mistake, Wanted,
    near::Near,
    pattern::Pattern,
    small_letter,
    typed::{key_and_value, split},
};

/// Where the words were found in a name. Later ones are better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    /// Only with a small typing mistake.
    Near,
    /// Somewhere inside a word.
    Inside,
    /// Every typed word starts a word of the name.
    WordStart,
    /// The same, and the name starts with the first typed word.
    NameStart,
    /// The typed text is the whole name, with or without its ending.
    Exact,
}

/// One search: the words of a name in small letters, and what else a result must be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    typed: String,
    text: String,
    words: Vec<String>,
    filter: Option<Filter>,
    details: Vec<(Detail, String)>,
    inside: Option<Inside>,
    /// What the whole name must look like.
    patterns: Vec<Pattern>,
    /// Each must be in the path of the folder, in small letters.
    paths: Vec<String>,
    /// Names of tags, in small letters.
    tags: Vec<String>,
    mistake: Option<Mistake>,
    /// Names with small typing mistakes count too.
    near: Option<Near>,
}

impl Words {
    /// Splits what was typed at spaces. `None` when nothing is left to search for.
    ///
    /// `type:`, `ext:`, `changed:`, `size:`, `path:`, `tag:` and the keys of [`Detail`] narrow the search.
    /// A word with `*` or `?`, and what follows `regex:`, is compared with the whole name.
    /// What follows `text:` or `pattern:` is looked for inside files.
    pub fn parse(typed: &str) -> Option<Self> {
        let typed: String = typed.chars().filter(|letter| *letter != '\0').collect();
        let parts = split(&typed);
        let (mut filter, mut details, mut words) = (Filter::default(), Vec::new(), Vec::new());
        let (mut patterns, mut paths, mut tags, mut mistake) = (Vec::new(), Vec::new(), Vec::new(), None);
        let small = |text: &str| text.chars().map(small_letter).collect::<String>();
        for part in parts.parts {
            // No name holds a colon, so nothing that could be found is taken away.
            if let Some((key, value)) = key_and_value(part) {
                if let Some(detail) = Detail::ALL.into_iter().find(|detail| detail.key() == key) {
                    details.extend((!value.is_empty()).then(|| (detail, value.to_owned())));
                    continue;
                }
                match (key.as_str(), value.is_empty()) {
                    ("tag" | "path" | "regex", true) => {}
                    ("tag", _) => tags.push(small(value)),
                    ("path", _) => paths.push(small(&value.replace('/', "\\"))),
                    ("regex", _) => match Pattern::regex(value) {
                        Some(pattern) => patterns.push(pattern),
                        None => mistake = Some(Mistake::Pattern),
                    },
                    _ => match filter.take(&key, &value.to_ascii_lowercase()) {
                        Ok(true) => {}
                        Ok(false) => {
                            // One letter is a drive. No name holds a colon, so this finds nothing.
                            mistake = (part.find(':') > Some(1)).then_some(Mistake::Filter(key)).or(mistake);
                            words.push(small(part));
                        }
                        Err(wrong) => mistake = Some(wrong),
                    },
                }
            } else if part.contains(['*', '?']) {
                patterns.extend(Pattern::wildcards(part));
            } else {
                words.push(small(part));
            }
        }
        let filter = Some(filter).filter(|filter| *filter != Filter::default());
        let inside = parts.inside.map(|(mark, text)| Inside::parse(mark, text));
        let has_any = !words.is_empty() || filter.is_some() || !details.is_empty() || inside.is_some();
        let has_more = !patterns.is_empty() || !paths.is_empty() || !tags.is_empty() || mistake.is_some();
        let text = words.join(" ");
        let near = None;
        (has_any || has_more).then(|| Self {
            typed: typed.clone(),
            text,
            words,
            filter,
            details,
            inside,
            patterns,
            paths,
            tags,
            mistake,
            near,
        })
    }

    /// The same for a clock that adds `seconds` to world time, so that a day begins when it does for the user.
    pub fn on_clock(mut self, seconds: i64) -> Self {
        if let Some(filter) = &mut self.filter {
            filter.clock = seconds;
        }
        self
    }

    /// The same, but names with small typing mistakes count too. `None` when that would find nothing more.
    pub fn nearly(&self) -> Option<Self> {
        if self.near.is_some() || self.needs_files() || self.mistake.is_some() {
            return None;
        }
        Some(Self { near: Some(Near::new(&self.words)?), ..self.clone() })
    }

    /// Whether names with small typing mistakes count.
    pub fn is_near(&self) -> bool {
        self.near.is_some()
    }

    /// What could not be understood. The rest still counts, but alone it finds nothing.
    pub fn mistake(&self) -> Option<&Mistake> {
        self.mistake.as_ref()
    }

    /// Names of tags in small letters. A result must have all of them.
    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    /// Whether something was typed for names as a whole, which may take long.
    pub fn has_patterns(&self) -> bool {
        !self.patterns.is_empty()
    }

    /// Whether only some folders are searched.
    pub fn has_paths(&self) -> bool {
        !self.paths.is_empty()
    }

    /// Whether what is in `folder` may be shown.
    pub fn is_in(&self, folder: &Path) -> bool {
        self.paths.is_empty() || {
            let folder: String = folder.to_string_lossy().chars().map(small_letter).collect();
            self.is_in_small(folder.as_bytes())
        }
    }

    /// The same for a path that is in small letters already.
    pub fn is_in_small(&self, folder: &[u8]) -> bool {
        self.paths.iter().all(|path| find(folder, path.as_bytes()).is_some())
    }

    /// All of it, as it was typed.
    pub fn typed(&self) -> &str {
        &self.typed
    }

    /// The words that a name must contain, in small letters. Empty when only the rest counts.
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn wanted(&self) -> Option<&Wanted> {
        self.filter.as_ref()?.wanted.as_ref()
    }

    /// What a photo, a song or a document must say about itself.
    pub fn details(&self) -> &[(Detail, String)] {
        &self.details
    }

    /// What must be inside a file.
    pub fn inside(&self) -> Option<&Inside> {
        self.inside.as_ref()
    }

    /// Whether names are not enough and the files themselves must be opened.
    pub fn needs_files(&self) -> bool {
        self.inside.is_some() || !self.details.is_empty()
    }

    /// What kind, size and date must be.
    pub fn filter(&self) -> Option<&Filter> {
        self.filter.as_ref()
    }

    /// Whether these are only words of names, which every search understands.
    pub fn is_plain(&self) -> bool {
        let has_more = self.has_patterns() || self.has_paths() || !self.tags.is_empty() || self.mistake.is_some();
        self.filter.is_none() && !self.needs_files() && !has_more
    }

    /// Each word, in small letters.
    pub fn each(&self) -> impl Iterator<Item = &str> {
        self.words.iter().map(String::as_str)
    }

    /// The longest word. Fewest names contain it, so it is the one to look for first. Empty when each name must be
    /// looked at.
    pub fn longest(&self) -> &str {
        if self.near.is_some() {
            return "";
        }
        self.words.iter().max_by_key(|word| word.len()).map_or("", String::as_str)
    }

    /// True when every name that matches these words also matched `older`.
    pub fn narrows(&self, older: &Self) -> bool {
        let has_all =
            |old: &[String], new: &[String]| old.iter().all(|old| new.iter().any(|word| word.contains(old.as_str())));
        has_all(&older.words, &self.words)
            && has_all(&older.paths, &self.paths)
            && older.patterns.iter().all(|old| self.patterns.contains(old))
            && (older.filter.is_none() || older.filter == self.filter)
            && (older.near == self.near && older.mistake.is_none())
    }

    /// The same for a file or folder with everything that was typed about it, except for its folder.
    pub fn fits(&self, name: &[u8], is_folder: bool, size: u64, modified: u32, now: u32) -> Option<Place> {
        let place = self.place(name)?;
        self.filter.as_ref().is_none_or(|filter| filter.fits(name, is_folder, size, modified, now)).then_some(place)
    }

    /// How well `name`, already in small letters, matches. `None` when a word is missing.
    pub fn place(&self, name: &[u8]) -> Option<Place> {
        if !self.patterns.iter().all(|pattern| pattern.fits(name)) || self.is_only_a_mistake() {
            return None;
        }
        self.place_of_words(name).or_else(|| self.near.as_ref()?.fits(name).then_some(Place::Near))
    }

    fn is_only_a_mistake(&self) -> bool {
        self.mistake.is_some() && self.words.is_empty() && self.patterns.is_empty() && self.filter.is_none()
    }

    fn place_of_words(&self, name: &[u8]) -> Option<Place> {
        // Only the filter counts then, and all are equally good.
        let Some(first) = self.words.first() else { return Some(Place::Inside) };
        let mut starts_words = true;
        for word in &self.words {
            starts_words &= find(name, word.as_bytes())?;
        }
        Some(if !starts_words {
            Place::Inside
        } else if !name.starts_with(first.as_bytes()) {
            Place::WordStart
        } else if without_ending(name) == self.text.as_bytes() || name == self.text.as_bytes() {
            Place::Exact
        } else {
            Place::NameStart
        })
    }
}

/// `None` when `name` does not contain `word`, else whether it starts a word somewhere.
fn find(name: &[u8], word: &[u8]) -> Option<bool> {
    let first = *word.first()?;
    let last_start = name.len().checked_sub(word.len())?;
    let mut found = None;
    // Names are short, so a plain loop beats preparing a clever search.
    for (at, letter) in name[..=last_start].iter().enumerate() {
        if *letter == first && name[at..].starts_with(word) {
            // Bytes above 127 are part of a letter in another language.
            if at == 0 || (name[at - 1].is_ascii() && !name[at - 1].is_ascii_alphanumeric()) {
                return Some(true);
            }
            found = Some(false);
        }
    }
    found
}

fn without_ending(name: &[u8]) -> &[u8] {
    match name.iter().rposition(|letter| *letter == b'.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/search/words.rs"]
mod tests;
