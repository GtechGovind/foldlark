use super::*;

#[test]
fn own_files_then_place_then_age_then_depth_then_time() {
    let now = 400 * DAY;
    let order = [
        rank(Place::Exact, 0, 9, now, false),
        rank(Place::Exact, now, 1, now, true),
        rank(Place::NameStart, now, 9, now, false),
        rank(Place::NameStart, now - 2 * DAY, 1, now, false),
        rank(Place::NameStart, now - 3 * DAY, 1, now, false),
        rank(Place::NameStart, now - 2 * DAY, 2, now, false),
        rank(Place::WordStart, now, 1, now, false),
        rank(Place::Inside, now, 1, now, false),
        rank(Place::Inside, 0, 1, now, false),
        rank(Place::NameStart, now, 1, now, true),
        rank(Place::Inside, 0, 9, now, true),
        rank(Place::Near, now, 1, now, false),
        rank(Place::Near, now, 1, now, true),
    ];
    assert!(order.is_sorted_by(|better, worse| better > worse), "{order:?}");
    assert_eq!(order.map(is_aside).iter().filter(|aside| **aside).count(), 4);
    assert_eq!(order.map(is_near).iter().filter(|near| **near).count(), 2);
}
