//! The user's clock at any moment, also in the other half of the year.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime},
};

/// Windows counts time in steps of 100 ns since 1601. This is 1970.
const STEPS_BEFORE_1970: u64 = 116_444_736_000_000_000;
const STEPS_PER_SECOND: u64 = 10_000_000;

/// Seconds to add to world time for what the clock of this PC showed at `time`, with summer time as it was then.
pub fn clock_offset_at(time: SystemTime) -> i64 {
    let whole = time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_secs();
    // Windows knows no year after 30827. Such a date is broken, so its exact hour does not matter.
    local_seconds(whole).map_or(0, |local| local - whole as i64)
}

fn local_seconds(seconds: u64) -> Option<i64> {
    let steps = seconds.checked_mul(STEPS_PER_SECOND)?.checked_add(STEPS_BEFORE_1970)?;
    let world = FILETIME { dwLowDateTime: steps as u32, dwHighDateTime: (steps >> 32) as u32 };
    let (mut parts, mut local, mut there) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    // SAFETY: all pointers are to values that outlive the calls.
    unsafe {
        FileTimeToSystemTime(&world, &mut parts).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &parts, &mut local).ok()?;
        SystemTimeToFileTime(&local, &mut there).ok()?;
    }
    let steps = u64::from(there.dwHighDateTime) << 32 | u64::from(there.dwLowDateTime);
    Some((steps as i64 - STEPS_BEFORE_1970 as i64) / STEPS_PER_SECOND as i64)
}

#[cfg(test)]
#[path = "../../tests/unit/apps/clock.rs"]
mod tests;
