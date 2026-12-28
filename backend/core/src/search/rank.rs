//! The order of results, as one number.

use super::Place;

const DAY: u32 = 86_400;

/// A number that puts results in order: the highest is shown first.
///
/// What is aside, such as in a hidden folder or among the files of Windows, comes after all others, unless its whole
/// name was typed. Names with a typing mistake come after everything else. Then the place of the match decides, then how recent it is (a day, a week, a month, a year), then how
/// few folders it is inside, then the exact time.
/// `modified` and `now` are seconds since 1970, and `modified` is zero when unknown.
pub fn rank(place: Place, modified: u32, depth: u8, now: u32, is_aside: bool) -> u64 {
    let age = now.saturating_sub(modified);
    let recent = [DAY, 7 * DAY, 30 * DAY, 365 * DAY].iter().filter(|limit| age < **limit).count() as u64;
    let is_first = place != Place::Near && (!is_aside || place == Place::Exact);
    u64::from(is_first) << 56
        | (place as u64) << 48
        | u64::from(!is_aside) << 44
        | recent << 40
        | u64::from(u8::MAX - depth) << 32
        | u64::from(modified)
}

/// Whether the name was found only with a typing mistake.
pub fn is_near(rank: u64) -> bool {
    rank >> 48 == Place::Near as u64
}

/// Whether it is in a hidden folder or among the files of Windows.
pub fn is_aside(rank: u64) -> bool {
    rank >> 44 & 1 == 0
}

/// Whether the files of Windows or of programs are in this folder of a drive. The name has small letters.
pub fn is_of_system(name: &[u8]) -> bool {
    matches!(name, b"windows" | b"program files" | b"program files (x86)")
}

#[cfg(test)]
#[path = "../../tests/unit/search/rank.rs"]
mod tests;
