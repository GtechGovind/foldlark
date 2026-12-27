//! All names in one block of memory, in small letters, so one fast pass finds a word.
//!
//! One extra bit per byte remembers which letters were capitals, so the block holds each name once
//! and still gives it back exactly.

use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
};

use backend_core::search::small_letter;

/// Names added one after the other. A name's number is its place in that order.
#[derive(Default)]
pub struct NameBlock {
    /// Each name in small letters, followed by a zero.
    pub text: Vec<u8>,
    /// One bit per byte of `text`: this letter was a capital.
    pub capitals: Vec<u64>,
    /// Where each name starts in `text`.
    pub starts: Vec<u32>,
    /// The few names that small letters and capital bits cannot give back exactly.
    pub odd: HashMap<u32, OsString>,
}

impl NameBlock {
    pub fn len(&self) -> usize {
        self.starts.len()
    }

    /// Adds a name and returns its number, or `None` when the block is full at 4 GB.
    pub fn push(&mut self, name: &OsStr) -> Option<u32> {
        let id = u32::try_from(self.len()).ok()?;
        let start = u32::try_from(self.text.len()).ok()?;
        let text = name.to_string_lossy();
        let mut exact = name.to_str().is_some();
        // A small letter takes at most one byte more than its capital, and a capital at least two.
        make_room(&mut self.text, text.len() * 3 / 2 + 1);
        for letter in text.chars() {
            let small = small_letter(letter);
            if small != letter {
                exact &= small.len_utf8() == letter.len_utf8() && capital(small) == letter;
                let at = self.text.len();
                self.make_room_for_bits(at + 1);
                self.capitals[at / 64] |= 1 << (at % 64);
            }
            if small.is_ascii() {
                self.text.push(small as u8);
            } else {
                self.text.extend_from_slice(small.encode_utf8(&mut [0; 4]).as_bytes());
            }
        }
        if !exact {
            self.odd.insert(id, name.into());
        }
        self.finish(start);
        Some(id)
    }

    /// Adds name `id` of `other` without decoding it.
    pub fn push_from(&mut self, other: &Self, id: u32) {
        // A copy is never longer than the original, so these numbers always fit.
        let (new_id, start) = (self.len() as u32, self.text.len());
        let from = other.starts[id as usize] as usize;
        let name = other.small(id);
        make_room(&mut self.text, name.len() + 1);
        self.text.extend_from_slice(name);
        self.make_room_for_bits(self.text.len());
        for at in 0..name.len() {
            let bit = other.capitals[(from + at) / 64] >> ((from + at) % 64) & 1;
            self.capitals[(start + at) / 64] |= bit << ((start + at) % 64);
        }
        if let Some(odd) = other.odd.get(&id) {
            self.odd.insert(new_id, odd.clone());
        }
        self.finish(start as u32);
    }

    /// The name in small letters.
    pub fn small(&self, id: u32) -> &[u8] {
        &self.text[self.starts[id as usize] as usize..self.end(id)]
    }

    /// Where the text of name `id` ends.
    pub fn end(&self, id: u32) -> usize {
        self.starts.get(id as usize + 1).map_or(self.text.len(), |next| *next as usize) - 1
    }

    /// The name exactly as it was added.
    pub fn exact(&self, id: u32) -> OsString {
        if let Some(name) = self.odd.get(&id) {
            return name.clone();
        }
        let start = self.starts[id as usize] as usize;
        let small = String::from_utf8_lossy(self.small(id));
        let is_capital = |at: usize| self.capitals[(start + at) / 64] >> ((start + at) % 64) & 1 == 1;
        let name: String =
            small.char_indices().map(|(at, letter)| if is_capital(at) { capital(letter) } else { letter }).collect();
        name.into()
    }

    /// Erases a name in place, so no search finds it. Its number stays used.
    pub fn erase(&mut self, id: u32) {
        let end = self.end(id);
        self.text[self.starts[id as usize] as usize..end].fill(0);
        self.odd.remove(&id);
    }

    fn finish(&mut self, start: u32) {
        push(&mut self.text, 0);
        self.make_room_for_bits(self.text.len());
        push(&mut self.starts, start);
    }

    fn make_room_for_bits(&mut self, bytes: usize) {
        while self.capitals.len() * 64 < bytes {
            push(&mut self.capitals, 0);
        }
    }
}

/// Adds to a list that grows by an eighth. Doubling would waste up to half of the index's memory.
pub fn push<T>(list: &mut Vec<T>, value: T) {
    make_room(list, 1);
    list.push(value);
}

fn make_room<T>(list: &mut Vec<T>, more: usize) {
    if list.capacity() - list.len() < more {
        list.reserve_exact(more + list.len() / 8 + 1024);
    }
}

fn capital(letter: char) -> char {
    let mut capitals = letter.to_uppercase();
    match (capitals.next(), capitals.next()) {
        (Some(only), None) => only,
        _ => letter,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStringExt;

    #[test]
    fn every_name_comes_back_exactly_also_after_a_copy() {
        let mut names: Vec<OsString> =
            ["ReadMe.TXT", "ÀÉ ß ẞ", "İstanbul ıI", "ΣΑΣ ς", "報告書.Pdf", "Kelvin \u{212A}", "ǅ", "a", "Ⅷ", "𐐀x"]
                .map(OsString::from)
                .into();
        names.push(OsString::from_wide(&[0x41, 0xD800, 0x42]));
        let mut block = NameBlock::default();
        let mut copy = NameBlock::default();
        for name in &names {
            block.push(name).unwrap();
        }
        for id in 0..names.len() as u32 {
            copy.push_from(&block, id);
        }
        for (id, name) in names.iter().enumerate() {
            assert_eq!(&block.exact(id as u32), name);
            assert_eq!(&copy.exact(id as u32), name);
        }
        assert_eq!(block.small(0), b"readme.txt");
        assert_eq!(copy.text, block.text);
    }
}
