use super::*;
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn sizes_are_short() {
    let cases = [(0, "0 bytes"), (1023, "1023 bytes"), (1536, "1.5 KB"), (18 * 1024, "18 KB")];
    for (bytes, text) in cases {
        assert_eq!(size(bytes), text);
    }
    assert_eq!(size(1024 * 1024 - 1), "1.0 MB");
    assert_eq!(size(u64::MAX), "16384 PB");
}

#[test]
fn dates_are_as_people_say_them() {
    // Dec 27 2026, 14:00.
    let now = UNIX_EPOCH + Duration::from_secs(1_798_380_000);
    let ago = |hours: u64| date(Some(now - Duration::from_secs(hours * 3600)), now, 0);
    assert_eq!(date(Some(now), now, 0), "Just now");
    assert_eq!(date(Some(now - Duration::from_secs(18 * 60)), now, 0), "18 min ago");
    assert_eq!((ago(5), ago(15), ago(39)), ("5 h ago".into(), "Yesterday".into(), "Dec 25".into()));
    assert_eq!(ago(24 * 365), "Dec 27, 2025");
    // Someone 12 hours ahead is already in the next day.
    assert_eq!(date(Some(now - Duration::from_secs(5 * 3600)), now, 12 * 3600), "Yesterday");
    assert_eq!(date(Some(now + Duration::from_secs(48 * 3600)), now, 0), "Dec 29");
    assert_eq!(date(None, now, 0), "");
}
