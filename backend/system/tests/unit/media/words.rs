use std::fs;

use super::*;

/// Letters of 5 by 7 points.
const LETTERS: [(char, [u8; 7]); 6] = [
    ('H', [17, 17, 17, 31, 17, 17, 17]),
    ('E', [31, 16, 16, 30, 16, 16, 31]),
    ('L', [16, 16, 16, 16, 16, 16, 31]),
    ('T', [31, 4, 4, 4, 4, 4, 4]),
    ('I', [14, 4, 4, 4, 4, 4, 14]),
    ('F', [31, 16, 16, 30, 16, 16, 16]),
];

/// A white picture with large black letters.
fn picture_of(word: &str) -> Vec<u8> {
    const POINT: usize = 6;
    let (width, height) = ((word.len() * 6 + 8) * POINT, 15 * POINT);
    let row = (width * 3).next_multiple_of(4);
    let mut file = b"BM".to_vec();
    for number in [54 + row * height, 0, 54, 40, width, height, 1 | 24 << 16, 0, row * height, 0, 0, 0, 0] {
        file.extend((number as u32).to_le_bytes());
    }
    // From the lowest line up.
    for y in (0..height).rev() {
        let mut line = vec![255; row];
        for x in 0..width {
            let (at, y) = ((x / POINT).wrapping_sub(4), (y / POINT).wrapping_sub(4));
            let letter = word.chars().nth(at / 6).and_then(|wanted| LETTERS.iter().find(|(one, _)| *one == wanted));
            let is_black = at / 6 < word.len()
                && y < 7
                && at % 6 < 5
                && letter.is_some_and(|(_, rows)| rows[y] >> (4 - at % 6) & 1 == 1);
            if is_black {
                line[x * 3..x * 3 + 3].fill(0);
            }
        }
        file.extend(line);
    }
    file
}

#[test]
fn windows_reads_a_word_or_says_which_language_is_missing() {
    let folder = crate::free_folder::free_folder("words");
    let path = folder.join("words.bmp");
    fs::write(&path, picture_of("THE HILL FILE TITLE".replace(' ', "").as_str())).unwrap();
    let found = picture_text(&path, &|| false);
    let stopped = picture_text(&path, &|| true);
    fs::remove_dir_all(&folder).unwrap();
    let found = found.unwrap();
    // A PC without any reader names the languages.
    if OcrEngine::TryCreateFromUserProfileLanguages().is_ok() {
        assert!(found.text.contains("HILL") || found.text.contains("TITLE"), "{found:?}");
        assert_eq!(stopped, Err(MediaError::Stopped));
    } else {
        assert!(!found.missing.is_empty(), "{found:?}");
    }
}

#[test]
fn a_missing_language_has_its_name() {
    // Nobody makes a reader for it.
    let name = missing_name("tlh").or_else(|| missing_name("la"));
    assert!(name.is_some_and(|name| !name.is_empty()));
}
