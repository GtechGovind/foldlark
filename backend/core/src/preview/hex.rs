//! Bytes as people read them: numbers of two signs, and the letters they stand for.

use std::fmt::Write as _;

/// One row, such as "4D 5A 90 00  MZ..". `wide` is how many bytes a whole row has, so that the letters of a
/// short last row stay in their column.
pub fn hex_row(bytes: &[u8], wide: usize) -> String {
    let mut row = String::with_capacity(wide * 4 + 2);
    for at in 0..wide {
        // Two halves are easier to count.
        if at > 0 && at == wide / 2 {
            row.push(' ');
        }
        // Writing to a String cannot fail.
        let _ = match bytes.get(at) {
            Some(byte) => write!(row, "{byte:02X} "),
            None => write!(row, "   "),
        };
    }
    row.push(' ');
    // Other letters depend on the encoding, which nobody knows here.
    row.extend(bytes.iter().map(|byte| if (0x20..0x7F).contains(byte) { char::from(*byte) } else { '.' }));
    row
}

/// How many signs [`hex_row`] has.
pub const fn hex_letters(wide: usize) -> usize {
    wide * 4 + 2
}

/// A place in the file, with as many signs as the last one needs.
pub fn hex_place(place: u64, size: u64) -> String {
    let digits = if size > u64::from(u32::MAX) { 12 } else { 8 };
    format!("{place:0digits$X}")
}

#[cfg(test)]
#[path = "../../tests/unit/preview/hex.rs"]
mod tests;
