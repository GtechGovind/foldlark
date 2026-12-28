//! Finds the objects of a PDF file.
//!
//! It looks through the whole file and does not use the table of places at its end. That table is wrong in many
//! files, and then the others have to look too.

use std::collections::{HashMap, HashSet};

use super::{
    crypt::Crypt,
    filter::unpack,
    object::{Dict, Object, Reader},
};
use plugin_api::viewer::MAX_PAGES;

/// References that lead to references.
const LONGEST_WAY: usize = 8;

#[derive(Clone, Copy)]
enum Place {
    /// Where its value begins, and its generation.
    File(usize, u32),
    /// In an unpacked stream: which one, and where.
    Packed(usize, usize),
}

pub struct Store {
    bytes: Vec<u8>,
    places: HashMap<u32, Place>,
    packed: Vec<Vec<u8>>,
    /// What the file says about itself, the newest last.
    facts: Vec<Dict>,
    catalog: Option<u32>,
    crypt: Option<Crypt>,
}

/// A page, with what it takes over from the ones above it.
pub struct Page {
    pub facts: Dict,
    pub resources: Dict,
    /// Left, bottom, right and top of what is shown.
    pub area: [f64; 4],
    /// Quarter turns to the right.
    pub turns: u8,
}

impl Store {
    /// `None` when its text is protected and the password does not open it.
    pub fn new(bytes: Vec<u8>, password: &str) -> Option<Self> {
        let (mut store, packed) = Self::unprotected(bytes);
        if let Some(protection) = store.newest("Encrypt") {
            let id = store.newest("ID");
            let id = id.as_ref().and_then(|id| id.list().first()?.text()).unwrap_or_default();
            store.crypt = Some(Crypt::new(protection.dict()?, id, password)?);
        }
        for number in packed {
            store.unpack_objects(number);
        }
        Some(store)
    }

    /// The file before anything protected in it is opened, and which streams hold more objects.
    fn unprotected(bytes: Vec<u8>) -> (Self, Vec<u32>) {
        let mut found = Found::default();
        found.look_through(&bytes);
        let Found { places, packed, facts, catalog } = found;
        (Self { bytes, places, packed: Vec::new(), facts, catalog, crypt: None }, packed)
    }

    /// What a file says about how it is protected.
    pub fn protection(bytes: &[u8]) -> Option<Dict> {
        Self::unprotected(bytes.to_vec()).0.newest("Encrypt")?.dict().cloned()
    }

    /// Something that the file says about itself.
    fn newest(&self, name: &str) -> Option<Object> {
        self.facts.iter().rev().find_map(|facts| facts.get(name)).map(|value| self.resolve(value))
    }

    /// The object behind a reference, or the value itself.
    pub fn resolve(&self, value: &Object) -> Object {
        let mut value = value.clone();
        for _ in 0..LONGEST_WAY {
            let Object::Reference(number) = value else { return value };
            value = self.object(number);
        }
        Object::Nothing
    }

    /// A value of `dict`, with its reference followed.
    pub fn get(&self, dict: &Dict, name: &str) -> Object {
        dict.get(name).map_or(Object::Nothing, |value| self.resolve(value))
    }

    pub fn dict(&self, dict: &Dict, name: &str) -> Dict {
        self.get(dict, name).dict().cloned().unwrap_or_default()
    }

    fn object(&self, number: u32) -> Object {
        let value = match self.places.get(&number) {
            Some(Place::File(at, _)) => Reader::new(&self.bytes, *at).next(),
            Some(Place::Packed(stream, at)) => {
                self.packed.get(*stream).and_then(|bytes| Reader::new(bytes, *at).next())
            }
            None => None,
        };
        value.unwrap_or(Object::Nothing)
    }

    /// The unpacked bytes of the stream behind `value`.
    pub fn stream(&self, value: &Object) -> Option<Vec<u8>> {
        let number = if let Object::Reference(number) = value { Some(*number) } else { None };
        let Object::Stream(facts, start) = self.resolve(value) else { return None };
        let mut bytes = self.raw(&facts, start).to_vec();
        if let (Some(crypt), Some(number)) = (&self.crypt, number)
            && facts.get("Type").and_then(Object::name) != Some("XRef")
        {
            let generation = match self.places.get(&number) {
                Some(Place::File(_, generation)) => *generation,
                _ => 0,
            };
            bytes = crypt.open(&bytes, number, generation);
        }
        let one_or_more = |name: &str, short: &str| match self.get(&facts, name) {
            Object::Nothing => match self.get(&facts, short) {
                Object::Nothing => Vec::new(),
                Object::List(all) => all,
                one => vec![one],
            },
            Object::List(all) => all,
            one => vec![one],
        };
        let steps = one_or_more("Filter", "F");
        let details = one_or_more("DecodeParms", "DP");
        for (at, step) in steps.iter().enumerate() {
            let details = details.get(at).map(|details| self.resolve(details));
            bytes = unpack(bytes, self.resolve(step).name()?, details.as_ref().and_then(Object::dict))?;
        }
        Some(bytes)
    }

    /// The bytes as they are in the file. Its length is often wrong, so its end is looked for as well.
    fn raw(&self, facts: &Dict, start: usize) -> &[u8] {
        let rest = self.bytes.get(start..).unwrap_or_default();
        if let Some(length) = self.get(facts, "Length").number().map(|length| length as usize)
            && let Some(after) = rest.get(length..)
            && after[..after.len().min(12)].trim_ascii_start().starts_with(b"end")
        {
            return &rest[..length];
        }
        let end = memchr::memmem::find(rest, b"endstream").unwrap_or(rest.len());
        &rest[..end]
    }

    fn unpack_objects(&mut self, number: u32) {
        let Some(Place::File(place, _)) = self.places.get(&number).copied() else { return };
        let value = Object::Reference(number);
        let (Some(bytes), Object::Stream(facts, _)) = (self.stream(&value), self.resolve(&value)) else { return };
        let number = |name| facts.get(name).and_then(Object::number).map_or(0, |number| number as usize);
        let (count, first) = (number("N"), number("First"));
        let mut reader = Reader::new(&bytes, 0);
        let mut found = Vec::new();
        for _ in 0..count.min(bytes.len()) {
            let (Some(Object::Number(number)), Some(Object::Number(at))) = (reader.next(), reader.next()) else {
                break;
            };
            found.push((number as u32, first.saturating_add(at as usize)));
        }
        let stream = self.packed.len();
        for (number, at) in found {
            // One that comes later in the file replaces this one.
            if !matches!(self.places.get(&number), Some(Place::File(other, _)) if *other > place) {
                self.places.insert(number, Place::Packed(stream, at));
            }
        }
        self.packed.push(bytes);
    }

    /// All pages in their order.
    pub fn pages(&self) -> Vec<Page> {
        let root = self.newest("Root").or_else(|| Some(self.resolve(&Object::Reference(self.catalog?))));
        let Some(top) = root.as_ref().and_then(|root| root.dict()?.get("Pages")) else { return Vec::new() };
        let mut pages = Vec::new();
        // From the last to the first, so that taking from the end goes in order.
        let mut waiting = vec![(top.clone(), Dict::new())];
        let mut seen = HashSet::new();
        while let Some((value, above)) = waiting.pop() {
            if let Object::Reference(number) = value
                && !seen.insert(number)
            {
                continue;
            }
            let value = self.resolve(&value);
            let Some(facts) = value.dict() else { continue };
            let mut all = above;
            for name in ["Resources", "MediaBox", "CropBox", "Rotate"] {
                if let Some(value) = facts.get(name) {
                    all.insert(name.into(), value.clone());
                }
            }
            if let Object::List(below) = self.get(facts, "Kids") {
                waiting.extend(below.into_iter().rev().map(|kid| (kid, all.clone())));
            } else if pages.len() < MAX_PAGES {
                pages.push(self.page(facts.clone(), &all));
            }
        }
        pages
    }

    fn page(&self, facts: Dict, all: &Dict) -> Page {
        let area = |name| {
            let sides: Vec<f64> =
                self.get(all, name).list().iter().filter_map(|side| self.resolve(side).number()).collect();
            let [a, b, c, d] = sides[..] else { return None };
            Some([a.min(c), b.min(d), a.max(c), b.max(d)]).filter(|area| area[2] > area[0] && area[3] > area[1])
        };
        let paper = area("MediaBox").unwrap_or([0., 0., 612., 792.]);
        let shown = area("CropBox").map_or(paper, |crop| {
            [crop[0].max(paper[0]), crop[1].max(paper[1]), crop[2].min(paper[2]), crop[3].min(paper[3])]
        });
        let area = if shown[2] > shown[0] && shown[3] > shown[1] { shown } else { paper };
        let turns = self.get(all, "Rotate").number().map_or(0, |angle| (angle as i64).rem_euclid(360) / 90);
        Page { facts, resources: self.dict(all, "Resources"), area, turns: turns as u8 }
    }

    /// Everything that is drawn on a page.
    pub fn content(&self, page: &Page) -> Vec<u8> {
        let parts = match page.facts.get("Contents") {
            Some(value) => match self.resolve(value) {
                Object::List(parts) => parts,
                _ => vec![value.clone()],
            },
            None => Vec::new(),
        };
        let mut all = Vec::new();
        for part in parts {
            all.extend(self.stream(&part).unwrap_or_default());
            all.push(b'\n');
        }
        all
    }
}

#[derive(Default)]
struct Found {
    places: HashMap<u32, Place>,
    /// Streams that hold more objects.
    packed: Vec<u32>,
    /// What the file says about itself, the newest last.
    facts: Vec<Dict>,
    catalog: Option<u32>,
}

impl Found {
    fn look_through(&mut self, bytes: &[u8]) {
        let mut at = 0;
        while let Some(found) = memchr::memmem::find(&bytes[at..], b"obj") {
            let word = at + found;
            at = word + 3;
            let Some((number, generation)) = numbers_before(bytes, word) else { continue };
            self.places.insert(number, Place::File(at, generation));
            let mut reader = Reader::new(bytes, at);
            let Some(value) = reader.next() else { continue };
            at = reader.at.max(at).min(bytes.len());
            let kind = value.dict().and_then(|facts| facts.get("Type")?.name());
            match kind {
                Some("ObjStm") => self.packed.push(number),
                Some("Catalog") => self.catalog = Some(number),
                _ => {}
            }
            if let Object::Stream(facts, start) = value {
                // Not into the stream: another PDF file could be in it.
                if let Some(Object::Number(length)) = facts.get("Length")
                    && let Some(after) = start.checked_add(*length as usize)
                    && bytes
                        .get(after..)
                        .is_some_and(|rest| rest[..rest.len().min(12)].trim_ascii_start().starts_with(b"endstream"))
                {
                    at = after;
                }
                if facts.get("Type").and_then(Object::name) == Some("XRef") {
                    self.facts.push(facts);
                }
            }
        }
        for found in memchr::memmem::find_iter(bytes, b"trailer") {
            if let Some(Object::Dict(facts)) = Reader::new(bytes, found + b"trailer".len()).next() {
                self.facts.push(facts);
            }
        }
    }
}

/// Reads `12 0 ` backwards from the word `obj`.
fn numbers_before(bytes: &[u8], word: usize) -> Option<(u32, u32)> {
    let mut at = word;
    let mut number = || {
        let end = bytes[..at].iter().rposition(|byte| !byte.is_ascii_whitespace())? + 1;
        let start = bytes[..end].iter().rposition(|byte| !byte.is_ascii_digit()).map_or(0, |before| before + 1);
        at = start;
        std::str::from_utf8(&bytes[start..end]).ok()?.parse().ok()
    };
    let generation = number()?;
    Some((number()?, generation))
}

#[cfg(test)]
#[path = "../../tests/unit/pdf/store.rs"]
mod tests;
