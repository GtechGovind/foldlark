//! Turns a system time into UTC text without a date library.

use std::{fmt::Write as _, time::SystemTime};

use crate::items::{calendar, day_of};

/// Appends `time` as `2026-12-27T14:02:11.052Z`. Times before 1970 become 1970.
pub fn write_utc(time: SystemTime, out: &mut String) {
    let since = time.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let second = since.as_secs() % 86_400;
    let (year, month, day) = calendar(day_of(time, 0).max(0));
    // Writing to a String cannot fail.
    let _ = write!(
        out,
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        second / 3600,
        second / 60 % 60,
        second % 60,
        since.subsec_millis()
    );
}

#[cfg(test)]
#[path = "../../tests/unit/logs/time.rs"]
mod tests;
