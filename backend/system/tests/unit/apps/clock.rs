use super::super::start_of_today;
use super::*;

#[test]
fn the_clock_agrees_with_midnight_and_never_fails() {
    const DAY: i64 = 24 * 60 * 60;
    let midnight = start_of_today();
    let seconds = midnight.duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    assert_eq!((seconds + clock_offset_at(midnight)) % DAY, 0);
    for time in [UNIX_EPOCH - Duration::from_secs(5), UNIX_EPOCH, UNIX_EPOCH + Duration::from_secs(1 << 39)] {
        assert!(clock_offset_at(time).abs() <= 14 * 60 * 60);
    }
}
