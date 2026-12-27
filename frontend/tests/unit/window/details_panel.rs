use super::*;

#[test]
fn a_date_has_its_day_and_time() {
    // Dec 27 2026, 14:00.
    let now = UNIX_EPOCH + Duration::from_secs(1_798_380_000);
    let ago = |minutes: u64| when(now - Duration::from_secs(minutes * 60), now, 0);
    assert_eq!((ago(0), ago(5 * 60 + 55)), ("Today, 14:00".into(), "Today, 08:05".into()));
    assert_eq!((ago(15 * 60), ago(39 * 60)), ("Yesterday, 23:00".into(), "25 Dec, 23:00".into()));
    assert_eq!(ago(365 * 24 * 60), "27 Dec 2025, 14:00");
    // Someone 12 hours ahead is already in the next day.
    assert_eq!(when(now, now, 12 * 3600), "Today, 02:00");
    assert_eq!(when(now - Duration::from_secs(3 * 3600), now, 12 * 3600), "Yesterday, 23:00");
    assert_eq!(when(UNIX_EPOCH - Duration::from_secs(60), now, 0), "31 Dec 1969, 23:59");
}
