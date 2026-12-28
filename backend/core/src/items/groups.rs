//! Divides a folder's items by what they have in common: when they changed, their type, size or first letter.

use super::{Item, ItemKind, Kind, SortBy, SortOrder, sort::type_ranks};
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DAY: i64 = 24 * 60 * 60;

/// When something was changed, as people say it. Each part leaves out the ones before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

/// About how large a file is. Each step leaves out the ones before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeStep {
    Empty,
    /// Under 16 KB.
    Tiny,
    /// Under 1 MB.
    Small,
    /// Under 128 MB.
    Medium,
    /// Under 1 GB.
    Large,
    Huge,
}

/// What the items of a group have in common.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Common {
    Age(Age),
    Kind(Kind),
    /// Files of a kind that has no name of its own. In capital letters, and empty without an ending.
    Ending(String),
    Size(SizeStep),
    /// The first letter as a capital, `0` for all digits and `#` for all signs.
    Letter(char),
}

/// Items of the same group that follow each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub common: Common,
    pub items: usize,
    /// Only its title is shown.
    pub is_folded: bool,
}

impl Group {
    /// The rows it has on screen.
    pub fn rows(&self) -> usize {
        if self.is_folded { 0 } else { self.items }
    }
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

    /// Whether `date` is one of the last `days`, today with them. A date in the future is too.
    pub fn is_within(&self, days: i64, date: Option<SystemTime>) -> bool {
        date.is_some_and(|date| day_of(date, self.offset) > self.day - days)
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

impl SizeStep {
    fn of(size: u64) -> Self {
        const KB: u64 = 1024;
        match size {
            0 => Self::Empty,
            _ if size < 16 * KB => Self::Tiny,
            _ if size < KB * KB => Self::Small,
            _ if size < 128 * KB * KB => Self::Medium,
            _ if size < KB * KB * KB => Self::Large,
            _ => Self::Huge,
        }
    }
}

/// The group of names that start like this one.
fn letter(name: &str) -> char {
    match name.chars().next() {
        Some(first) if first.is_numeric() => '0',
        Some(first) if first.is_alphabetic() => first.to_uppercase().next().unwrap_or(first),
        _ => '#',
    }
}

/// Of a folder among sizes and types.
const FOLDERS: i64 = i64::MIN;
/// Endings without a name of their own come after the kinds that have one.
const ENDINGS: i64 = 1_000;

/// One number for each item: the same in one group, and smaller in one that comes earlier.
fn group_ranks(items: &[Item], by: SortBy, today: Today) -> Vec<i64> {
    match by {
        SortBy::Date => items.iter().map(|item| today.age(item.modified).rank()).collect(),
        SortBy::Name => items
            .iter()
            .map(|item| match letter(&item.name) {
                '#' => 0,
                '0' => 1,
                // Small letters give the order of the names too.
                letter => letter.to_lowercase().next().unwrap_or(letter) as i64 + 2,
            })
            .collect(),
        SortBy::Size => {
            let rank = |item: &Item| match item.kind {
                ItemKind::Folder => FOLDERS,
                // The largest come first.
                ItemKind::File => -(SizeStep::of(item.size) as i64),
            };
            items.iter().map(rank).collect()
        }
        SortBy::Type => {
            let rank = |(item, ending): (&Item, i64)| match Kind::of(item) {
                Kind::Folder => FOLDERS,
                Kind::Other => ENDINGS + ending,
                kind => kind as i64,
            };
            items.iter().zip(type_ranks(items)).map(rank).collect()
        }
    }
}

fn common(item: &Item, by: SortBy, today: Today) -> Common {
    match (by, Kind::of(item)) {
        (SortBy::Date, _) => Common::Age(today.age(item.modified)),
        (SortBy::Name, _) => Common::Letter(letter(&item.name)),
        (_, Kind::Folder) => Common::Kind(Kind::Folder),
        (SortBy::Size, _) => Common::Size(SizeStep::of(item.size)),
        (SortBy::Type, Kind::Other) => Common::Ending(item.ending().to_uppercase()),
        (SortBy::Type, kind) => Common::Kind(kind),
    }
}

/// Brings items of the same group together and keeps the order inside each one. Gives the group of each item as
/// a number, for [`groups`].
///
/// The groups follow the order of the folder when it is sorted by the same column.
pub fn group_items(items: &[Item], sorted: &mut [usize], by: SortBy, order: SortOrder, today: Today) -> Vec<i64> {
    let ranks = group_ranks(items, by, today);
    // The newest and the largest come first, and types and letters from A to Z.
    let is_turned = order.by == by && order.descending != matches!(by, SortBy::Date | SortBy::Size);
    let keep_folders = order.folders_first;
    sorted.sort_by_key(|&item| match ranks[item] {
        FOLDERS if keep_folders => FOLDERS,
        rank if is_turned => !rank,
        rank => rank,
    });
    ranks
}

/// The groups of rows that [`group_items`] has ordered. Filtered rows are fine too.
pub fn groups(items: &[Item], visible: &[usize], by: SortBy, ranks: &[i64], today: Today) -> Vec<Group> {
    let same = visible.chunk_by(|&a, &b| ranks[a] == ranks[b]);
    same.map(|rows| Group { common: common(&items[rows[0]], by, today), items: rows.len(), is_folded: false }).collect()
}

/// Takes the rows of folded groups away. Their titles stay.
pub fn fold(groups: &mut [Group], visible: &mut Vec<usize>, folded: &[Common]) {
    if folded.is_empty() {
        return;
    }
    let (mut from, mut kept) = (0, 0);
    for group in groups {
        group.is_folded = folded.contains(&group.common);
        let rows = from..from + group.items;
        from = rows.end;
        if !group.is_folded {
            visible.copy_within(rows, kept);
            kept += group.items;
        }
    }
    visible.truncate(kept);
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

/// The first day of a month, counted from 1970. The other way round than [`calendar`].
///
/// Years are counted from March, so the leap day comes last.
pub fn first_day(year: i64, month: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let of_year = (153 * ((month + 9) % 12) + 2) / 5;
    year * 365 + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + of_year - 719_468
}

#[cfg(test)]
#[path = "../../tests/unit/items/groups.rs"]
mod tests;
