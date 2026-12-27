//! Typing letters in the file list jumps to the name that starts with them.

use super::Item;
use std::time::{Duration, Instant};

/// After a pause this long, the next letter starts a new word.
const PAUSE: Duration = Duration::from_secs(1);

/// The letters typed so far.
#[derive(Clone, Debug, Default)]
pub struct Jump {
    typed: String,
    last: Option<Instant>,
}

impl Jump {
    /// Adds typed `letters` and returns the row to go to, or `None` when no name fits.
    ///
    /// `focused` is the current row. The search goes down from it and starts again at the
    /// top. The same letter again and again goes through all names that start with it.
    pub fn letters(
        &mut self,
        letters: &str,
        now: Instant,
        items: &[Item],
        visible: &[usize],
        focused: Option<usize>,
    ) -> Option<usize> {
        if self.last.is_none_or(|last| now.duration_since(last) >= PAUSE) {
            self.typed.clear();
        }
        let first = self.typed.is_empty();
        self.typed.extend(letters.chars().flat_map(char::to_lowercase));
        self.last = Some(now);

        let below = focused.map_or(0, |row| row + 1);
        // A longer word may still fit the current row. A new word looks for the next one.
        let from = if first { below } else { focused.unwrap_or(0) };
        find(&self.typed, items, visible, from).or_else(|| {
            let letter = self.typed.chars().next()?;
            // The first letter alone was just looked for.
            let repeated = !first && self.typed.chars().all(|other| other == letter);
            repeated.then(|| find(letter.encode_utf8(&mut [0; 4]), items, visible, below))?
        })
    }
}

fn find(typed: &str, items: &[Item], visible: &[usize], from: usize) -> Option<usize> {
    if typed.is_empty() {
        return None;
    }
    let (above, below) = visible.split_at(from.min(visible.len()));
    let mut fits = |&position: &usize| {
        let mut small = items[position].name.chars().flat_map(char::to_lowercase);
        typed.chars().all(|letter| small.next() == Some(letter))
    };
    below.iter().position(&mut fits).map(|row| row + above.len()).or_else(|| above.iter().position(&mut fits))
}

#[cfg(test)]
mod tests {
    use super::super::names::tests::file;
    use super::*;

    #[test]
    fn letters_build_a_word_and_a_pause_starts_a_new_one() {
        let items = ["apple", "Banana", "bird", "Blue", "Élan"].map(file);
        let rows = [0, 1, 2, 3, 4];
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut jump = Jump::default();
        let mut type_at = |ms, letters, focused| jump.letters(letters, at(ms), &items, &rows, focused);
        assert_eq!(type_at(0, "b", None), Some(1));
        assert_eq!(type_at(300, "i", Some(1)), Some(2));
        assert_eq!(type_at(600, "x", Some(2)), None);
        // The same letter goes on to the next name and around to the top.
        assert_eq!(type_at(2000, "b", Some(2)), Some(3));
        assert_eq!(type_at(2300, "b", Some(3)), Some(1));
        assert_eq!(type_at(2600, "B", Some(1)), Some(2));
        assert_eq!(type_at(4000, "é", Some(2)), Some(4));
        assert_eq!(type_at(6000, "e", Some(4)), None);
    }

    #[test]
    fn only_visible_rows_are_found() {
        let items = ["a1", "b", "a2"].map(file);
        let mut jump = Jump::default();
        assert_eq!(jump.letters("a", Instant::now(), &items, &[1, 2], Some(7)), Some(1));
        assert_eq!(Jump::default().letters("a", Instant::now(), &items, &[], None), None);
        assert_eq!(Jump::default().letters("", Instant::now(), &items, &[1, 2], None), None);
    }
}
