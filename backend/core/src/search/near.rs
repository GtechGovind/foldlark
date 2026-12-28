//! Finds a name in spite of a small typing mistake: a letter too many, a missing one, a wrong one, or two swapped.

/// Shorter words are too easily another word.
const SHORTEST: usize = 4;
/// From this many letters on, two mistakes are fine.
const LONG: usize = 8;
/// Longer words are not compared letter by letter.
const LONGEST: usize = 32;

/// The typed words, ready to be compared with many names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Near(Vec<Word>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Word {
    text: String,
    letters: Vec<char>,
    /// The letters as bits, see [`bit`].
    bits: u32,
    mistakes: usize,
}

impl Near {
    /// `None` when every word has to be exactly as it was typed.
    pub fn new(words: &[String]) -> Option<Self> {
        let words: Vec<Word> = words.iter().map(|word| Word::new(word)).collect();
        words.iter().any(|word| word.mistakes > 0).then_some(Self(words))
    }

    /// Whether each word is in `name`, or something close to it starts a word of the name. `name` has small letters.
    pub fn fits(&self, name: &[u8]) -> bool {
        let Ok(name) = std::str::from_utf8(name) else { return false };
        let bits = name.chars().fold(0, |bits, letter| bits | bit(letter));
        self.0.iter().all(|word| {
            // Most names are out after this, so millions of them take only a moment.
            (word.bits & !bits).count_ones() as usize <= word.mistakes
                && (name.contains(&word.text) || word.mistakes > 0 && word.starts_a_word_of(name))
        })
    }
}

impl Word {
    fn new(word: &str) -> Self {
        let letters: Vec<char> = word.chars().collect();
        // A wrong digit is another year or number, not a mistake.
        let is_exact = letters.len() > LONGEST || letters.iter().any(|letter| !letter.is_alphabetic());
        let mistakes = match letters.len() {
            _ if is_exact => 0,
            ..SHORTEST => 0,
            SHORTEST..LONG => 1,
            _ => 2,
        };
        let bits = letters.iter().fold(0, |bits, letter| bits | bit(*letter));
        Self { text: word.into(), letters, bits, mistakes }
    }

    fn starts_a_word_of(&self, name: &str) -> bool {
        let words = name.split(|letter: char| !letter.is_alphanumeric());
        words.filter(|word| !word.is_empty()).any(|word| self.is_close_to(word))
    }

    /// Counts the mistakes between the typed word and each beginning of `other`, one row for each letter of `other`.
    fn is_close_to(&self, other: &str) -> bool {
        let count = self.letters.len();
        let (mut before, mut last, mut now) = ([0; LONGEST + 1], [0; LONGEST + 1], [0; LONGEST + 1]);
        for (at, cost) in last.iter_mut().enumerate() {
            *cost = at;
        }
        let mut previous = None;
        for (row, letter) in other.chars().take(count + self.mistakes).enumerate() {
            now[0] = row + 1;
            for at in 0..count {
                let own = self.letters[at];
                let changed = last[at] + usize::from(own != letter);
                now[at + 1] = changed.min(last[at + 1] + 1).min(now[at] + 1);
                if at > 0 && own != letter && previous == Some(own) && self.letters[at - 1] == letter {
                    now[at + 1] = now[at + 1].min(before[at - 1] + 1);
                }
            }
            if now[count] <= self.mistakes {
                return true;
            }
            (before, last, now) = (last, now, before);
            previous = Some(letter);
        }
        false
    }
}

/// One of 32 bits. Different letters may share one, which only lets a few more names through.
fn bit(letter: char) -> u32 {
    1 << (letter as u32 % 32)
}

#[cfg(test)]
#[path = "../../tests/unit/search/near.rs"]
mod tests;
