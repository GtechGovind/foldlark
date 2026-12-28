//! Tells text from other data, finds its encoding and turns it into a `String`.

/// How the letters of a text file are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Windows1252,
}

/// Windows-1252 differs from Unicode only in these 32 places. Unused ones keep their number.
const WINDOWS_1252_80_TO_9F: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’',
    '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
];

/// Finds the encoding from the first bytes of a file, and how many of them are the encoding mark.
///
/// `whole` says that `head` is the entire file. Returns `None` when it is not text.
pub fn detect(head: &[u8], whole: bool) -> Option<(Encoding, usize)> {
    if head.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Some((Encoding::Utf8, 3));
    }
    for (mark, encoding) in [([0xFF, 0xFE], Encoding::Utf16Le), ([0xFE, 0xFF], Encoding::Utf16Be)] {
        if let Some(text) = head.strip_prefix(&mark) {
            let is_text = !utf16_units(text, encoding).any(|unit| is_control(u32::from(unit)));
            return is_text.then_some((encoding, 2));
        }
    }
    // Zero bytes mean UTF-16. A few in good UTF-8 do not: a crash can leave them in a log.
    let zeros = head.iter().filter(|byte| **byte == 0).count();
    if zeros > 0
        && (zeros * 4 >= head.len() || std::str::from_utf8(head).is_err_and(|error| error.error_len().is_some()))
    {
        // The right byte order gives the most common letters.
        return [Encoding::Utf16Le, Encoding::Utf16Be]
            .into_iter()
            .filter_map(|encoding| Some((plausible_utf16(head, encoding)?, encoding)))
            .max_by_key(|(common, _)| *common)
            .map(|(_, encoding)| (encoding, 0));
    }
    // Text has almost no control characters. Packed data has about one in ten.
    if head.iter().filter(|byte| is_control(u32::from(**byte))).count() > head.len() / 50 {
        return None;
    }
    let encoding = match std::str::from_utf8(head) {
        // The last letter may be cut in half, but only when more of the file follows.
        Err(error) if whole || error.error_len().is_some() => mostly_utf8(head),
        _ => Encoding::Utf8,
    };
    Some((encoding, 0))
}

/// A whole small file as text, in whatever encoding it is. `None` when it is not text.
pub fn to_text(file: &[u8]) -> Option<String> {
    let (encoding, mark) = detect(file, true)?;
    Some(encoding.decode(&file[mark..]))
}

/// Decides for text with wrong bytes. One bad byte must not spoil a whole UTF-8 file, and
/// Windows-1252 text almost never has letters that are right in UTF-8.
fn mostly_utf8(text: &[u8]) -> Encoding {
    let (mut right, mut wrong) = (0, 0);
    for chunk in text.utf8_chunks() {
        right += chunk.valid().chars().filter(|letter| !letter.is_ascii()).count();
        wrong += chunk.invalid().len();
    }
    if right > wrong { Encoding::Utf8 } else { Encoding::Windows1252 }
}

/// Counts units below 256 when bytes without a mark can be UTF-16 text. `None` when they cannot.
fn plausible_utf16(bytes: &[u8], encoding: Encoding) -> Option<usize> {
    let mut common = 0;
    // A cut pair at the end only gives a surrogate, which is not checked here.
    for unit in utf16_units(bytes, encoding) {
        match unit {
            0xE000..=0xF8FF | 0xFFFE | 0xFFFF => return None,
            unit if is_control(u32::from(unit)) => return None,
            0..=0xFF => common += 1,
            _ => {}
        }
    }
    Some(common)
}

/// A control character that text files do not use.
fn is_control(code: u32) -> bool {
    matches!(code, 0..=8 | 0x0E..=0x1A | 0x1C..=0x1F)
}

/// The text of a file, or of its beginning when it is not `whole`. `None` when it is no text.
pub fn read_text(bytes: &[u8], whole: bool) -> Option<String> {
    let (encoding, mark) = detect(bytes, whole)?;
    Some(encoding.decode(&bytes[mark..]))
}

fn utf16_units(bytes: &[u8], encoding: Encoding) -> impl Iterator<Item = u16> {
    bytes.as_chunks().0.iter().map(move |pair| match encoding {
        Encoding::Utf16Be => u16::from_be_bytes(*pair),
        _ => u16::from_le_bytes(*pair),
    })
}

impl Encoding {
    /// Bytes in the smallest letter.
    pub(super) fn unit(self) -> usize {
        match self {
            Self::Utf16Le | Self::Utf16Be => 2,
            Self::Utf8 | Self::Windows1252 => 1,
        }
    }

    /// Whether the unit at the start of `bytes` is a line end.
    pub(super) fn is_newline(self, bytes: &[u8]) -> bool {
        match self {
            Self::Utf16Le => bytes.starts_with(&[b'\n', 0]),
            Self::Utf16Be => bytes.starts_with(&[0, b'\n']),
            Self::Utf8 | Self::Windows1252 => bytes.first() == Some(&b'\n'),
        }
    }

    /// How many bytes at the start of `bytes` belong to the letter before them.
    pub(super) fn rest_of_letter(self, bytes: &[u8]) -> usize {
        match self {
            Self::Utf8 => bytes.iter().take(3).take_while(|byte| *byte & 0xC0 == 0x80).count(),
            Self::Windows1252 => 0,
            _ => match utf16_units(bytes, self).next() {
                Some(0xDC00..=0xDFFF) => 2,
                _ => 0,
            },
        }
    }

    /// Turns bytes into text. Bytes that do not fit the encoding never stop it.
    pub fn decode(self, bytes: &[u8]) -> String {
        match self {
            // The first part of a big file may be plain letters and hide that it is Windows-1252,
            // so bytes that are not UTF-8 are read that way.
            Self::Utf8 => bytes
                .utf8_chunks()
                .flat_map(|chunk| chunk.valid().chars().chain(chunk.invalid().iter().map(|byte| windows_1252(*byte))))
                .collect(),
            Self::Windows1252 => bytes.iter().map(|byte| windows_1252(*byte)).collect(),
            _ => char::decode_utf16(utf16_units(bytes, self))
                .map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect(),
        }
    }
}

fn windows_1252(byte: u8) -> char {
    match byte {
        0x80..=0x9F => WINDOWS_1252_80_TO_9F[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/encoding.rs"]
mod tests;
