//! The order of results, as one number.

use super::Place;

const DAY: u32 = 86_400;

/// A number that puts results in order: the highest is shown first.
///
/// The place of the match decides, then how recent it is (a day, a week, a month, a year),
/// then how few folders it is inside, then the exact time.
/// `modified` and `now` are seconds since 1970, and `modified` is zero when unknown.
pub fn rank(place: Place, modified: u32, depth: u8, now: u32) -> u64 {
    let age = now.saturating_sub(modified);
    let recent = [DAY, 7 * DAY, 30 * DAY, 365 * DAY].iter().filter(|limit| age < **limit).count() as u64;
    (place as u64) << 48 | recent << 40 | u64::from(u8::MAX - depth) << 32 | u64::from(modified)
}

#[cfg(test)]
#[path = "../../tests/unit/search/rank.rs"]
mod tests;
