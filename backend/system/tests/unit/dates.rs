use std::time::Duration;

use super::*;

#[test]
fn a_date_is_written_as_windows_does() {
    // Noon, so it is the same day in most places. The order and the signs are up to the user.
    let date = full_date(UNIX_EPOCH + Duration::from_secs(1_798_459_200)).unwrap();
    assert!(date.contains("26") && date.contains(' ') && date.len() >= 12, "{date}");
    assert!(full_date(UNIX_EPOCH - Duration::from_secs(1_000_000_000)).unwrap().contains("38"));
}
