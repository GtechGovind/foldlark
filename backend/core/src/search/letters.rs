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
mod tests {
    use super::*;

    #[test]
    fn capitals_become_small_in_any_language() {
        let small: String = "ReÉÑ ÄŽ ПРИ ΣΑΣ İI 報".chars().map(small_letter).collect();
        assert_eq!(small, "reéñ äž при σασ ii 報");
    }
}
