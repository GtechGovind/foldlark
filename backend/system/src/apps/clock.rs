//! The user's clock at any moment, also in the other half of the year.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime},
};

use crate::dates::{SECONDS_TO_1970, STEPS_PER_SECOND, file_time, steps};

/// Seconds to add to world time for what the clock of this PC showed at `time`, with summer time as it was then.
pub fn clock_offset_at(time: SystemTime) -> i64 {
    let whole = time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_secs();
    // Windows knows no year after 30827. Such a date is broken, so its exact hour does not matter.
    local_seconds(whole).map_or(0, |local| local - whole as i64)
}

fn local_seconds(seconds: u64) -> Option<i64> {
    let world = file_time(seconds.checked_add(SECONDS_TO_1970)?.checked_mul(STEPS_PER_SECOND)?);
    let (mut parts, mut local, mut there) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    // SAFETY: all pointers are to values that outlive the calls.
    unsafe {
        FileTimeToSystemTime(&world, &mut parts).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &parts, &mut local).ok()?;
        SystemTimeToFileTime(&local, &mut there).ok()?;
    }
    Some((steps(there) / STEPS_PER_SECOND) as i64 - SECONDS_TO_1970 as i64)
}

#[cfg(test)]
#[path = "../../tests/unit/apps/clock.rs"]
mod tests;
