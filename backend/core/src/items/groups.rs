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
}

impl Today {
    pub fn new(now: SystemTime, offset: i64) -> Self {
        Self { day: day_of(now, offset), offset }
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
mod tests {
    use super::super::{ItemKind, sort_items};
    use super::*;

    /// Wednesday, December 23 2026, 14:00.
    const NOW: u64 = 1_798_034_400;

    fn ago(days: u64) -> Option<SystemTime> {
        Some(UNIX_EPOCH + Duration::from_secs(NOW - days * DAY as u64))
    }

    fn today() -> Today {
        Today::new(UNIX_EPOCH + Duration::from_secs(NOW), 0)
    }

    fn item(name: &str, kind: ItemKind, modified: Option<SystemTime>) -> Item {
        Item { name: name.into(), kind, size: 0, modified, hidden: false, system: false, cloud_only: false }
    }

    #[test]
    fn every_date_has_one_age() {
        let ages = [0, 1, 2, 3, 9, 10, 22, 23, 356, 357].map(|days| today().age(ago(days)));
        use Age::*;
        let expected =
            [Today, Yesterday, ThisWeek, LastWeek, LastWeek, ThisMonth, ThisMonth, Month(11), Month(1), Year(2025)];
        assert_eq!(ages, expected);
        assert_eq!(today().age(None), Unknown);
        assert_eq!(today().age(Some(UNIX_EPOCH + Duration::from_secs(NOW + 9 * DAY as u64))), Today);
        // Someone 12 hours ahead is already in the next day.
        let ahead = super::Today::new(UNIX_EPOCH + Duration::from_secs(NOW), 12 * 60 * 60);
        assert_eq!(ahead.age(Some(UNIX_EPOCH + Duration::from_secs(NOW - 5 * 60 * 60))), Yesterday);
    }

    #[test]
    fn a_newer_date_never_has_an_older_group() {
        let ranks: Vec<i64> = (0..2000).map(|days| today().age(ago(days)).rank()).collect();
        assert!(ranks.is_sorted());
    }

    #[test]
    fn groups_keep_folders_first_and_the_chosen_order_inside() {
        use ItemKind::{File, Folder};
        let items = [
            item("b", File, ago(0)),
            item("old folder", Folder, ago(400)),
            item("a", File, ago(0)),
            item("new folder", Folder, ago(0)),
            item("c", File, ago(1)),
            item("no date", File, None),
        ];
        let show = |order: SortOrder| {
            let mut sorted = sort_items(&items, order, &|| false).unwrap();
            group_items(&items, &mut sorted, order, today());
            let names: Vec<_> = sorted.iter().map(|&item| items[item].name.clone()).collect();
            (names, groups(&items, &sorted, today()))
        };
        let (names, found) = show(SortOrder::default());
        assert_eq!(names, ["new folder", "a", "b", "c", "old folder", "no date"]);
        let found: Vec<_> = found.iter().map(|group| (group.age, group.items)).collect();
        assert_eq!(found, [(Age::Today, 3), (Age::Yesterday, 1), (Age::Year(2025), 1), (Age::Unknown, 1)]);
        let (names, _) = show(SortOrder { by: SortBy::Date, descending: false });
        assert_eq!(names[0], "no date");
        assert_eq!(names[5], "b");
    }

    #[test]
    fn the_calendar_knows_leap_years() {
        assert_eq!(calendar(0), (1970, 1, 1));
        assert_eq!(calendar(11_016), (2000, 2, 29));
        assert_eq!(calendar(-1), (1969, 12, 31));
    }
}
