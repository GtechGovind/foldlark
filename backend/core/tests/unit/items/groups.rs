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
    let ranks: Vec<i64> = (0..20_000).map(|days| today().in_months().age(ago(days)).rank()).collect();
    assert!(ranks.is_sorted() && ranks.iter().all(|rank| *rank < Age::Unknown.rank()));
}

#[test]
fn photos_of_earlier_years_are_grouped_by_month() {
    let age = |days| today().in_months().age(ago(days));
    assert_eq!(
        [age(1), age(30), age(357), age(388)],
        [Age::Yesterday, Age::Month(11), Age::MonthOf(2025, 12), Age::MonthOf(2025, 11),]
    );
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
    let (names, _) = show(SortOrder { by: SortBy::Date, ..SortOrder::default() });
    assert_eq!(names[0], "no date");
    assert_eq!(names[5], "b");
}

#[test]
fn the_calendar_knows_leap_years() {
    assert_eq!(calendar(0), (1970, 1, 1));
    assert_eq!(calendar(11_016), (2000, 2, 29));
    assert_eq!(calendar(-1), (1969, 12, 31));
}
