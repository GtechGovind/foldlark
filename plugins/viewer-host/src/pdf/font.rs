//! What the codes of a font mean, and how wide its letters are.

use std::collections::HashMap;

use super::{
    names::{self, Codes},
    object::{Dict, Object, Reader},
    store::Store,
};

/// One font can hardly have more letters.
const MOST: usize = 70_000;

/// Widths of Helvetica from the space to `~`. Files do not repeat them for this font and its likes.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556,
    556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833,
    722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556,
    556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334,
    260, 334, 584,
];

pub struct Font {
    /// What the font itself says, which is right more often than its codes.
    meanings: HashMap<u32, String>,
    /// Of fonts with codes of one byte.
    letters: Vec<Option<char>>,
    /// Codes have two bytes, and the font does not hold a list for them.
    is_wide: bool,
    /// The codes are Unicode.
    is_unicode: bool,
    widths: HashMap<u32, f32>,
    usual_width: f32,
}

/// One letter as it is in the content: its code, text and width. A width of 1 is the size of the font.
pub struct Letter {
    pub text: String,
    pub width: f32,
    /// Words are pulled apart at this one.
    pub is_space: bool,
}

impl Font {
    pub fn new(facts: &Dict, store: &Store) -> Self {
        let meanings = facts.get("ToUnicode").and_then(|map| store.stream(map)).map(|map| meanings(&map));
        let meanings = meanings.unwrap_or_default();
        let kind = store.get(facts, "Subtype");
        if kind.name() == Some("Type0") {
            return Self::wide(facts, meanings, store);
        }
        let scale = match kind.name() {
            // These say themselves how large a letter is.
            Some("Type3") => {
                let matrix = store.get(facts, "FontMatrix");
                matrix.list().first().and_then(Object::number).map_or(0.001, |scale| scale.abs() as f32)
            }
            _ => 0.001,
        };
        let first = store.get(facts, "FirstChar").number().unwrap_or(0.) as u32;
        let listed = store.get(facts, "Widths");
        let widths = listed.list().iter().take(256).enumerate().filter_map(|(at, width)| {
            Some((first.checked_add(at as u32)?, store.resolve(width).number()? as f32 * scale))
        });
        let mut widths: HashMap<u32, f32> = widths.collect();
        let name = store.get(facts, "BaseFont").name().unwrap_or_default().to_owned();
        let mut usual_width = 0.5;
        if widths.is_empty() {
            if name.contains("Courier") {
                usual_width = 0.6;
            } else {
                widths.extend((32..).zip(HELVETICA).map(|(code, width)| (code, f32::from(width) / 1000.)));
            }
        }
        Self { meanings, letters: letters(facts, store), is_wide: false, is_unicode: false, widths, usual_width }
    }

    fn wide(facts: &Dict, meanings: HashMap<u32, String>, store: &Store) -> Self {
        let below = store.get(facts, "DescendantFonts");
        let below = below.list().first().map(|font| store.resolve(font));
        let below = below.as_ref().and_then(Object::dict).cloned().unwrap_or_default();
        let mut widths = HashMap::new();
        // Either `first [width width ...]` or `first last width`.
        let listed: Vec<Object> = store.get(&below, "W").list().iter().map(|value| store.resolve(value)).collect();
        let mut listed = listed.iter();
        while let (Some(first), Some(next)) = (listed.next().and_then(Object::number), listed.next()) {
            let first = first as u32;
            if let Object::List(all) = next {
                let all = all.iter().filter_map(|width| Some(store.resolve(width).number()? as f32 / 1000.));
                widths.extend((first..).zip(all));
            } else if let (Some(last), Some(width)) = (next.number(), listed.next().and_then(Object::number)) {
                let last = (last as u32).min(first.saturating_add(MOST as u32));
                widths.extend((first..=last).map(|code| (code, width as f32 / 1000.)));
            }
            if widths.len() > MOST {
                break;
            }
        }
        let codes = store.get(facts, "Encoding");
        let is_unicode = codes.name().is_some_and(|name| name.contains("UCS2") || name.contains("UTF16"));
        let usual_width = store.get(&below, "DW").number().map_or(1., |width| width as f32 / 1000.);
        Self { meanings, letters: Vec::new(), is_wide: true, is_unicode, widths, usual_width }
    }

    /// The letters that `codes` stand for.
    pub fn read(&self, codes: &[u8]) -> impl Iterator<Item = Letter> {
        codes.chunks(if self.is_wide { 2 } else { 1 }).map(|code| {
            let is_space = code == b" ";
            let code = code.iter().fold(0, |all, byte| all << 8 | u32::from(*byte));
            let text = match self.meanings.get(&code) {
                Some(text) => text.clone(),
                None if self.is_unicode => char::from_u32(code).map(String::from).unwrap_or_default(),
                None => self.letters.get(code as usize).copied().flatten().map(String::from).unwrap_or_default(),
            };
            Letter { text, width: self.widths.get(&code).copied().unwrap_or(self.usual_width), is_space }
        })
    }
}

/// The letters of the 256 codes of a font.
fn letters(facts: &Dict, store: &Store) -> Vec<Option<char>> {
    let value = store.get(facts, "Encoding");
    let base = value.name().map(str::to_owned).or_else(|| {
        let base = store.get(value.dict()?, "BaseEncoding");
        base.name().map(str::to_owned)
    });
    let codes = match base.as_deref() {
        Some("MacRomanEncoding") => Codes::Mac,
        Some("StandardEncoding") => Codes::Standard,
        Some(_) => Codes::Windows,
        None if store.get(facts, "Subtype").name() == Some("Type1") => Codes::Standard,
        None => Codes::Windows,
    };
    let mut letters: Vec<_> = (0..=255).map(|code| codes.letter(code)).collect();
    let changes = value.dict().map(|value| store.get(value, "Differences")).unwrap_or(Object::Nothing);
    let mut at = 0;
    for change in changes.list() {
        match store.resolve(change) {
            Object::Number(code) => at = code as usize,
            Object::Name(name) => {
                if let Some(letter) = letters.get_mut(at) {
                    *letter = names::letter(&name);
                }
                at = at.saturating_add(1);
            }
            _ => {}
        }
    }
    letters
}

/// Reads the list with which a font says what its codes mean.
fn meanings(list: &[u8]) -> HashMap<u32, String> {
    let number = |text: &[u8]| text.iter().take(4).fold(0, |all, byte| all << 8 | u32::from(*byte));
    let words = |text: &[u8]| -> Vec<u16> {
        text.chunks(2).map(|pair| u16::from_be_bytes([pair[0], pair.get(1).copied().unwrap_or(0)])).collect()
    };
    let letters = |words: &[u16]| {
        let text = String::from_utf16_lossy(words);
        text.chars().filter(|letter| !letter.is_control()).collect::<String>()
    };
    let mut found = HashMap::new();
    let mut reader = Reader::new(list, 0);
    let mut held = Vec::new();
    while let Some(value) = reader.next() {
        let Object::Word(word) = value else {
            held.push(value);
            continue;
        };
        match word.as_slice() {
            b"endbfchar" => {
                for pair in held.as_chunks::<2>().0 {
                    if let (Some(code), Some(text)) = (pair[0].text(), pair[1].text()) {
                        found.insert(number(code), letters(&words(text)));
                    }
                }
            }
            b"endbfrange" => {
                for range in held.as_chunks::<3>().0 {
                    let (Some(first), Some(last)) = (range[0].text(), range[1].text()) else { continue };
                    let codes = (number(first)..=number(last)).take(MOST);
                    if let Some(text) = range[2].text() {
                        let mut words = words(text);
                        for code in codes {
                            found.insert(code, letters(&words));
                            if let Some(last) = words.last_mut() {
                                *last = last.wrapping_add(1);
                            }
                        }
                    } else {
                        for (code, text) in codes.zip(range[2].list()) {
                            found.insert(code, letters(&words(text.text().unwrap_or_default())));
                        }
                    }
                }
            }
            _ => {}
        }
        held.clear();
        if found.len() > MOST {
            break;
        }
    }
    found
}

#[cfg(test)]
#[path = "../../tests/unit/pdf/font.rs"]
mod tests;
