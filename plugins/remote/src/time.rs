//! Dates as servers write them. All of them are in world time.

use std::time::{SystemTime, UNIX_EPOCH};

const DAY: u64 = 24 * 60 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: u32,
    pub month: u32,
    pub day: u32,
}

pub fn seconds_now() -> u64 {
    seconds_of(SystemTime::now())
}

/// Seconds since 1970, and 0 for anything before.
pub fn seconds_of(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// Seconds since 1970. `None` for a date that does not exist or is before that.
pub fn seconds(date: Date, hour: u32, minute: u32, second: u32) -> Option<u64> {
    let Date { year, month, day } = date;
    if !(1970..10_000).contains(&year) || !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let days = days_before(year, month) + u64::from(day.checked_sub(1)?);
    if day > 31 || date_of(days) != date {
        return None;
    }
    Some(days * DAY + u64::from(hour * 3600 + minute * 60 + second))
}

/// Days from the start of 1970 to the first of this month.
fn days_before(year: u32, month: u32) -> u64 {
    // Years that begin in March have the odd day at their end.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let year = u64::from(year);
    year * 365 + year / 4 - year / 100 + year / 400 + u64::from((153 * month + 2) / 5) - 719_468
}

fn date_of(days: u64) -> Date {
    let mut year = (days / 366) as u32 + 1970;
    while days_before(year + 1, 1) <= days {
        year += 1;
    }
    let mut month = 12;
    while days_before(year, month) > days {
        month -= 1;
    }
    Date { year, month, day: (days - days_before(year, month)) as u32 + 1 }
}

pub fn year_of(seconds: u64) -> u32 {
    date_of(seconds / DAY).year
}

/// Such as "20240102030405".
pub fn compact(seconds: u64) -> String {
    let (Date { year, month, day }, rest) = (date_of(seconds / DAY), seconds % DAY);
    format!("{year:04}{month:02}{day:02}{:02}{:02}{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

/// Such as "Tue, 02 Jan 2024 03:04:05 GMT", in web answers.
pub fn from_web(text: &str) -> Option<u64> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut words = text.split_once(", ")?.1.split(' ');
    let day = words.next()?.parse().ok()?;
    let month = words.next()?;
    let month = MONTHS.iter().position(|own| *own == month)? as u32 + 1;
    let year = words.next()?.parse().ok()?;
    let mut clock = words.next()?.split(':').map(str::parse);
    let mut next = || clock.next()?.ok();
    seconds(Date { year, month, day }, next()?, next()?, next()?)
}

/// Such as "2024-01-02T03:04:05.000Z".
pub fn from_iso(text: &str) -> Option<u64> {
    let part = |from: usize, to: usize| text.get(from..to)?.parse().ok();
    let date = Date { year: part(0, 4)?, month: part(5, 7)?, day: part(8, 10)? };
    seconds(date, part(11, 13)?, part(14, 16)?, part(17, 19)?)
}

#[cfg(test)]
#[path = "../tests/unit/time.rs"]
mod tests;
