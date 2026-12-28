//! Dates and times as the user has chosen them in the settings of Windows.

use std::time::{SystemTime, UNIX_EPOCH};

use windows::{
    Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        Globalization::{DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    },
    core::PCWSTR,
};

/// Seconds from 1601, where Windows starts counting, to 1970.
const WINDOWS_TO_UNIX: u64 = 11_644_473_600;
/// Longer than any date or time.
const LONGEST: usize = 128;

/// Such as "28.12.2026 16:20". Never touches the disk. `None` for a time that Windows cannot name.
pub fn full_date(time: SystemTime) -> Option<String> {
    let seconds = match time.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs().checked_add(WINDOWS_TO_UNIX)?,
        Err(before) => WINDOWS_TO_UNIX.checked_sub(before.duration().as_secs())?,
    };
    let ticks = seconds.checked_mul(10_000_000)?;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut world, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: all pointers are to values on this stack.
    unsafe {
        FileTimeToSystemTime(&raw const file, &raw mut world).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &raw const world, &raw mut local).ok()?;
    }
    let (mut date, mut hour) = ([0; LONGEST], [0; LONGEST]);
    // SAFETY: Windows gets the length of each text with it. No name stands for the user's own settings.
    let (date_length, hour_length) = unsafe {
        let date_length = GetDateFormatEx(
            PCWSTR::null(),
            DATE_SHORTDATE,
            Some(&raw const local),
            PCWSTR::null(),
            Some(&mut date),
            PCWSTR::null(),
        );
        let hour_length =
            GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&raw const local), PCWSTR::null(), Some(&mut hour));
        (date_length, hour_length)
    };
    Some(format!("{} {}", text(&date, date_length)?, text(&hour, hour_length)?))
}

/// The length counts the zero at the end. Nothing was written when it is zero.
fn text(units: &[u16], length: i32) -> Option<String> {
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    units.get(..length).map(String::from_utf16_lossy)
}

#[cfg(test)]
#[path = "../tests/unit/dates.rs"]
mod tests;
