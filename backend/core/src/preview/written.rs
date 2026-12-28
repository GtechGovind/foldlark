//! Puts words that were read from a picture together again.

/// A line of text. Languages written without spaces get none.
pub fn line_of<'a>(words: impl IntoIterator<Item = &'a str>) -> String {
    let mut line = String::new();
    for word in words {
        let has_space = match (line.chars().last(), word.chars().next()) {
            (Some(before), Some(after)) => !(is_without_spaces(before) && is_without_spaces(after)),
            _ => false,
        };
        if has_space {
            line.push(' ');
        }
        line.push_str(word);
    }
    line
}

/// Chinese and Japanese signs. Korean has spaces.
fn is_without_spaces(letter: char) -> bool {
    matches!(u32::from(letter), 0x3001..=0x30FF | 0x31F0..=0x31FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF
        | 0xFF01..=0xFF9F | 0x20000..=0x3FFFF)
}

#[cfg(test)]
#[path = "../../tests/unit/preview/written.rs"]
mod tests;
