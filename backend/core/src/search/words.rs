//! What was typed, and how well a name matches it.

use super::{
    Detail, Filter, Inside, Wanted, small_letter,
    typed::{key_and_value, split},
};

/// Where the words were found in a name. Later ones are better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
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
}

impl Words {
    /// Splits what was typed at spaces. `None` when nothing is left to search for.
    ///
    /// `type:`, `changed:`, `size:` and the keys of [`Detail`] narrow the search.
    /// What follows `text:` or `pattern:` is looked for inside files.
    pub fn parse(typed: &str) -> Option<Self> {
        let typed: String = typed.chars().filter(|letter| *letter != '\0').collect();
        let parts = split(&typed);
        let (mut filter, mut details, mut words) = (Filter::default(), Vec::new(), Vec::new());
        for part in parts.parts {
            // No name holds a colon, so nothing that could be found is taken away.
            if let Some((key, value)) = key_and_value(part) {
                if let Some(detail) = Detail::ALL.into_iter().find(|detail| detail.key() == key) {
                    details.extend((!value.is_empty()).then(|| (detail, value.to_owned())));
                    continue;
                }
                if filter.take(&key, &value.to_ascii_lowercase()) {
                    continue;
                }
            }
            words.push(part.chars().map(small_letter).collect::<String>());
        }
        let filter = Some(filter).filter(|filter| *filter != Filter::default());
        let inside = parts.inside.map(|(mark, text)| Inside::parse(mark, text));
        let has_any = !words.is_empty() || filter.is_some() || !details.is_empty() || inside.is_some();
        has_any.then(|| Self { typed: typed.clone(), text: words.join(" "), words, filter, details, inside })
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
        self.filter.is_none() && !self.needs_files()
    }

    /// Each word, in small letters.
    pub fn each(&self) -> impl Iterator<Item = &str> {
        self.words.iter().map(String::as_str)
    }

    /// The longest word. Fewest names contain it, so it is the one to look for first.
    pub fn longest(&self) -> &str {
        self.words.iter().max_by_key(|word| word.len()).map_or("", String::as_str)
    }

    /// True when every name that matches these words also matched `older`.
    pub fn narrows(&self, older: &Self) -> bool {
        older.words.iter().all(|old| self.words.iter().any(|word| word.contains(old.as_str())))
            && (older.filter.is_none() || older.filter == self.filter)
    }

    /// How well `name`, already in small letters, matches. `None` when a word is missing.
    pub fn place(&self, name: &[u8]) -> Option<Place> {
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
