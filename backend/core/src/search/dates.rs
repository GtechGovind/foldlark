//! Dates as they are typed: a year, a month or a day.

use crate::items::calendar;

/// The first day of what was typed and the first day after it, counted from 1970.
///
/// Takes `2024`, `2024-05` and `2024-05-31`.
pub fn days(typed: &str) -> Option<(i64, i64)> {
    let mut parts = typed.split('-');
    let year = number(parts.next()?).filter(|year| (1601..=9999).contains(year))?;
    let month = parts.next().map(number);
    let day = parts.next().map(number);
    if parts.next().is_some() {
        return None;
    }
    Some(match (month, day) {
        (None, _) => (first(year, 1), first(year + 1, 1)),
        (Some(month), None) => {
            let month = month.filter(|month| (1..=12).contains(month))?;
            (first(year, month), if month == 12 { first(year + 1, 1) } else { first(year, month + 1) })
        }
        (Some(month), Some(day)) => {
            let (month, day) = (month?, day?);
            let at = first(year, month.clamp(1, 12)) + day - 1;
            // February 30th would be a day in March.
            (calendar(at) == (year, usize::try_from(month).ok()?, day)).then_some((at, at + 1))?
        }
    })
}

/// Whether more letters could still make a date of it.
pub fn is_unfinished(typed: &str) -> bool {
    typed.is_empty() || typed.ends_with('-') || typed.len() < 4 && number(typed).is_some()
}

fn number(typed: &str) -> Option<i64> {
    let is_plain = !typed.is_empty() && typed.len() <= 4 && typed.bytes().all(|letter| letter.is_ascii_digit());
    is_plain.then(|| typed.parse().ok()).flatten()
}

/// The first day of a month. Years are counted from March, so the leap day comes last.
fn first(year: i64, month: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let of_year = (153 * ((month + 9) % 12) + 2) / 5;
    year * 365 + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + of_year - 719_468
}

#[cfg(test)]
#[path = "../../tests/unit/search/dates.rs"]
mod tests;
