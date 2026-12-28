//! Divides a folder's items by when they were last changed, the newest first.

use super::{Item, SortBy, SortOrder};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DAY: i64 = 24 * 60 * 60;

/// When something was changed, as people say it. Each part leaves out the ones before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Age {
    Today,
    Yesterday,
    /// Weeks start on Monday.
    ThisWeek,
    LastWeek,
    ThisMonth,
    /// A month of this year, from 1 to 12.
    Month(usize),
    /// A year before this one.
    Year(i64),
    /// A month of a year before this one. Only photos are divided so finely.
    MonthOf(i64, usize),
    /// The date is not known.
    Unknown,
}

/// Items of the same age that follow each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    pub age: Age,
    pub items: usize,
}

/// The user's day. `offset` is what their clock adds to world time, in seconds.
#[derive(Clone, Copy, Debug)]
pub struct Today {
    day: i64,
    offset: i64,
    in_months: bool,
}

impl Today {
    pub fn new(now: SystemTime, offset: i64) -> Self {
        Self { day: day_of(now, offset), offset, in_months: false }
    }

    /// Divides the years before this one into their months.
    pub fn in_months(self) -> Self {
        Self { in_months: true, ..self }
    }

    /// The age of something changed at `date`. A date in the future counts as today.
    pub fn age(&self, date: Option<SystemTime>) -> Age {
        let Some(date) = date else { return Age::Unknown };
        let day = day_of(date, self.offset);
        let ((year, month, _), (this_year, this_month, _)) = (calendar(day), calendar(self.day));
        // The first day of 1970 was a Thursday.
        let monday = self.day - (self.day + 3).rem_euclid(7);
        if day >= self.day {
            Age::Today
        } else if day == self.day - 1 {
            Age::Yesterday
        } else if day >= monday {
            Age::ThisWeek
        } else if day >= monday - 7 {
            Age::LastWeek
        } else if (year, month) == (this_year, this_month) {
            Age::ThisMonth
        } else if year == this_year {
            Age::Month(month)
        } else if self.in_months {
            Age::MonthOf(year, month)
        } else {
            Age::Year(year)
        }
    }
}

impl Age {
    /// Smaller is newer.
    fn rank(self) -> i64 {
        match self {
            Self::Today => 0,
            Self::Yesterday => 1,
            Self::ThisWeek => 2,
            Self::LastWeek => 3,
            Self::ThisMonth => 4,
            Self::Month(month) => 20 - month as i64,
            Self::Year(year) => 1_000_000 - year,
            Self::MonthOf(year, month) => 1_000_000 - 12 * year - month as i64,
            Self::Unknown => i64::MAX,
        }
    }
}

/// Brings items of the same age together and keeps the order inside each group.
///
/// The newest group comes first, unless the user sorts by date with the oldest first.
pub fn group_items(items: &[Item], sorted: &mut [usize], order: SortOrder, today: Today) {
    let ranks: Vec<i64> = items.iter().map(|item| today.age(item.modified).rank()).collect();
    if order.by == SortBy::Date && !order.descending {
        sorted.sort_by_key(|&item| std::cmp::Reverse(ranks[item]));
    } else {
        sorted.sort_by_key(|&item| ranks[item]);
    }
}

/// The groups of rows that [`group_items`] has ordered. Filtered rows are fine too.
pub fn groups(items: &[Item], visible: &[usize], today: Today) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for &item in visible {
        let age = today.age(items[item].modified);
        match groups.last_mut() {
            Some(last) if last.age == age => last.items += 1,
            _ => groups.push(Group { age, items: 1 }),
        }
    }
    groups
}

/// Days since 1970 on the user's clock.
pub fn day_of(time: SystemTime, offset: i64) -> i64 {
    let whole = |time: Duration| i64::try_from(time.as_secs()).unwrap_or(i64::MAX / 2);
    let seconds = time.duration_since(UNIX_EPOCH).map_or_else(|before| -whole(before.duration()), whole);
    (seconds + offset).div_euclid(DAY)
}

/// Year, month and day of a day counted from 1970.
///
/// Counts from March 1st of year 0, so the leap day comes last, in blocks of 400 years.
pub fn calendar(day: i64) -> (i64, usize, i64) {
    let day = day + 719_468;
    let (block, day) = (day.div_euclid(146_097), day.rem_euclid(146_097));
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let of_month = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    (block * 400 + year + i64::from(month <= 2), month as usize, of_month)
}

#[cfg(test)]
#[path = "../../tests/unit/items/groups.rs"]
mod tests;
