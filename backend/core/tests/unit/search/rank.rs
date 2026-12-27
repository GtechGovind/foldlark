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
