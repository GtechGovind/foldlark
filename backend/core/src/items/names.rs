//! Rules about one name: its ending, how it is shown, and how it sorts.

use super::{Item, ItemKind};

impl Item {
    /// The ending without its dot, such as "jpg". Empty for folders and for names such as ".gitignore".
    pub fn ending(&self) -> &str {
        match self.name.rsplit_once('.') {
            Some((stem, ending)) if self.kind == ItemKind::File && !stem.is_empty() => ending,
            _ => "",
        }
    }

    /// The name to draw, without its ending when endings are switched off.
    pub fn shown_name(&self, with_ending: bool) -> &str {
        let ending = self.ending();
        if with_ending || ending.is_empty() { &self.name } else { &self.name[..self.name.len() - ending.len() - 1] }
    }
}

/// Adds bytes to `out` that sort in natural order when compared as they are.
///
/// Capital letters count as small ones. A number is written as its length and then its
/// digits, so a longer number is a larger one and "file2" comes before "file10".
pub(super) fn push_sort_text(name: &str, out: &mut Vec<u8>) {
    let mut rest = name;
    while let Some(letter) = rest.chars().next() {
        if letter.is_ascii_digit() {
            let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
            let number = rest[..end].trim_start_matches('0').as_bytes();
            out.push(b'0');
            out.extend(std::iter::repeat_n(u8::MAX, number.len() / 255));
            out.push((number.len() % 255) as u8);
            out.extend_from_slice(number);
            rest = &rest[end..];
            continue;
        }
        // Signs go before numbers and letters, as in File Explorer, so "_first" is on top.
        match letter {
            ':'..='@' => out.push(letter as u8 - b':' + 1),
            '['..='`' => out.push(letter as u8 - b'[' + 8),
            '{'..='~' => out.push(letter as u8 - b'{' + 14),
            _ if letter.is_ascii() => out.push(letter.to_ascii_lowercase() as u8),
            _ => push_lowercase(letter, out),
        }
        rest = &rest[letter.len_utf8()..];
    }
}

fn push_lowercase(letter: char, out: &mut Vec<u8>) {
    for small in letter.to_lowercase() {
        out.extend_from_slice(small.encode_utf8(&mut [0; 4]).as_bytes());
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub fn file(name: &str) -> Item {
        Item {
            name: name.into(),
            kind: ItemKind::File,
            size: 0,
            modified: None,
            hidden: false,
            system: false,
            cloud_only: false,
        }
    }

    pub fn folder(name: &str) -> Item {
        Item { kind: ItemKind::Folder, ..file(name) }
    }

    #[test]
    fn endings_are_hidden_only_where_there_is_one() {
        for (name, shown) in [
            ("photo.jpg", "photo"),
            ("a.tar.gz", "a.tar"),
            (".gitignore", ".gitignore"),
            ("odd.", "odd."),
            ("né.é", "né"),
        ] {
            assert_eq!(file(name).shown_name(false), shown);
            assert_eq!(file(name).shown_name(true), name);
        }
        assert_eq!(folder("version.2").shown_name(false), "version.2");
    }

    #[test]
    fn numbers_of_any_length_sort_by_value() {
        let text = |name: &str| {
            let mut out = Vec::new();
            push_sort_text(name, &mut out);
            out
        };
        let lengths = [1, 2, 254, 255, 256, 509, 510, 511];
        let numbers: Vec<_> = lengths.iter().map(|&digits| text(&"9".repeat(digits))).collect();
        assert!(numbers.is_sorted());
        assert_eq!(text("a007"), text("A7"));
        assert!(text("a0") < text("a1"));
    }
}
