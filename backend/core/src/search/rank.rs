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
mod tests {
    use super::*;

    #[test]
    fn place_then_age_then_depth_then_time() {
        let now = 400 * DAY;
        let order = [
            rank(Place::Exact, 0, 9, now),
            rank(Place::NameStart, now, 9, now),
            rank(Place::NameStart, now - 2 * DAY, 1, now),
            rank(Place::NameStart, now - 3 * DAY, 1, now),
            rank(Place::NameStart, now - 2 * DAY, 2, now),
            rank(Place::WordStart, now, 1, now),
            rank(Place::Inside, now, 1, now),
            rank(Place::Inside, 0, 1, now),
        ];
        assert!(order.is_sorted_by(|better, worse| better > worse), "{order:?}");
    }
}
