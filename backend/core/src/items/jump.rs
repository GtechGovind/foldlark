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
#[path = "../../tests/unit/items/jump.rs"]
mod tests;
