//! What was typed, and how well a name matches it.

use super::small_letter;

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

/// The words of one search, in small letters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    text: String,
    words: Vec<String>,
}

impl Words {
    /// Splits what was typed at spaces. `None` when nothing is left to search for.
    pub fn parse(typed: &str) -> Option<Self> {
        let small: String = typed.chars().filter(|letter| *letter != '\0').map(small_letter).collect();
        let words: Vec<String> = small.split_whitespace().map(String::from).collect();
        (!words.is_empty()).then(|| Self { text: words.join(" "), words })
    }

    /// The longest word. Fewest names contain it, so it is the one to look for first.
    pub fn longest(&self) -> &str {
        self.words.iter().max_by_key(|word| word.len()).map_or("", String::as_str)
    }

    /// True when every name that matches these words also matched `older`.
    pub fn narrows(&self, older: &Self) -> bool {
        older.words.iter().all(|old| self.words.iter().any(|word| word.contains(old.as_str())))
    }

    /// How well `name`, already in small letters, matches. `None` when a word is missing.
    pub fn place(&self, name: &[u8]) -> Option<Place> {
        let mut starts_words = true;
        for word in &self.words {
            starts_words &= find(name, word.as_bytes())?;
        }
        Some(if !starts_words {
            Place::Inside
        } else if !name.starts_with(self.words.first()?.as_bytes()) {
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
mod tests {
    use super::*;

    fn place(typed: &str, name: &str) -> Option<Place> {
        let name: String = name.chars().map(small_letter).collect();
        Words::parse(typed).unwrap().place(name.as_bytes())
    }

    #[test]
    fn better_places_come_later() {
        assert_eq!(place("report", "Report.docx"), Some(Place::Exact));
        assert_eq!(place("report.docx", "Report.docx"), Some(Place::Exact));
        assert_eq!(place("annual  report", "Annual Report.docx"), Some(Place::Exact));
        assert_eq!(place("rep", "Report.docx"), Some(Place::NameStart));
        assert_eq!(place("report annual", "Report_annual_2.docx"), Some(Place::NameStart));
        assert_eq!(place("report", "Annual-report.docx"), Some(Place::WordStart));
        assert_eq!(place("report", "xreport report"), Some(Place::WordStart));
        assert_eq!(place("port", "Report.docx"), Some(Place::Inside));
        assert_eq!(place("report x", "Report.pdf"), None);
        assert_eq!(place("longer than the name", "a"), None);
        assert!(Place::Exact > Place::NameStart && Place::NameStart > Place::WordStart);
    }

    #[test]
    fn every_language_and_mixed_capitals_match() {
        assert_eq!(place("ÜBER", "über.txt"), Some(Place::Exact));
        assert_eq!(place("отчёт", "Годовой ОТЧЁТ.pdf"), Some(Place::WordStart));
        assert_eq!(place("istanbul", "İSTANBUL.jpg"), Some(Place::Exact));
        assert_eq!(place("告", "報告書.txt"), Some(Place::Inside));
    }

    #[test]
    fn nothing_typed_is_no_search() {
        assert_eq!(Words::parse("  \0 "), None);
    }

    #[test]
    fn more_letters_or_words_narrow() {
        let words = |typed| Words::parse(typed).unwrap();
        assert!(words("report").narrows(&words("rep")));
        assert!(words("annual rep").narrows(&words("rep")));
        assert!(!words("re").narrows(&words("rep")));
        assert!(!words("annual").narrows(&words("rep")));
    }
}
