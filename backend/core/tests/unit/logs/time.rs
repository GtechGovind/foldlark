use std::time::Duration;

use super::*;

#[test]
fn a_time_is_written_in_utc_to_the_millisecond() {
    let text = |time: SystemTime| {
        let mut text = String::new();
        write_utc(time, &mut text);
        text
    };
    let leap_day = SystemTime::UNIX_EPOCH + Duration::from_millis(951_782_400_052);
    assert_eq!(text(leap_day), "2000-02-29T00:00:00.052Z");
    assert_eq!(text(leap_day + Duration::from_secs(86_399)), "2000-02-29T23:59:59.052Z");
    // Times before 1970 become 1970.
    assert_eq!(text(SystemTime::UNIX_EPOCH - Duration::from_secs(5)), "1970-01-01T00:00:00.000Z");
}
