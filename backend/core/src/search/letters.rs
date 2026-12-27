//! Letters without capitals, in every language.

/// The small form of `letter`. Always one letter, so typed words and names change in the same way.
///
/// The Turkish `İ` and `ı` become `i`, and the Greek end form `ς` becomes `σ`, so either spelling is found.
pub fn small_letter(letter: char) -> char {
    match letter {
        _ if letter.is_ascii() => letter.to_ascii_lowercase(),
        'İ' | 'ı' => 'i',
        'ς' => 'σ',
        _ => {
            let mut small = letter.to_lowercase();
            match (small.next(), small.next()) {
                (Some(only), None) => only,
                _ => letter,
            }
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/search/letters.rs"]
mod tests;
