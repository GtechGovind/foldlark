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
fn the_last_days_count_today_with_them() {
    let within = |days| [0, 1, 6, 7].map(|ago_days| today().is_within(days, ago(ago_days)));
    assert_eq!(within(1), [true, false, false, false]);
    assert_eq!(within(7), [true, true, true, false]);
    assert!(!today().is_within(7, None));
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
        let ranks = group_items(&items, &mut sorted, SortBy::Date, order, today());
        let names: Vec<_> = sorted.iter().map(|&item| items[item].name.clone()).collect();
        (names, groups(&items, &sorted, SortBy::Date, &ranks, today()))
    };
    let (names, found) = show(SortOrder::default());
    assert_eq!(names, ["new folder", "a", "b", "c", "old folder", "no date"]);
    let found: Vec<_> = found.iter().map(|group| (group.common.clone(), group.items)).collect();
    let expected = [(Age::Today, 3), (Age::Yesterday, 1), (Age::Year(2025), 1), (Age::Unknown, 1)];
    assert_eq!(found, expected.map(|(age, items)| (Common::Age(age), items)));
    let (names, _) = show(SortOrder { by: SortBy::Date, ..SortOrder::default() });
    assert_eq!(names[0], "no date");
    assert_eq!(names[5], "b");
}

/// The titles, and the names below them.
fn divided(items: &[Item], by: SortBy, order: SortOrder) -> Vec<(Common, Vec<String>)> {
    let mut sorted = sort_items(items, order, &|| false).unwrap();
    let ranks = group_items(items, &mut sorted, by, order, today());
    let mut rows = sorted.iter().map(|&item| items[item].name.clone());
    let groups = groups(items, &sorted, by, &ranks, today());
    groups.into_iter().map(|group| (group.common, rows.by_ref().take(group.items).collect())).collect()
}

#[test]
fn types_sizes_and_letters_make_groups_too() {
    use ItemKind::{File, Folder};
    let sized = |name, size| Item { size, ..item(name, File, None) };
    let items = [
        sized("b.PNG", 20 * 1024),
        sized("été.jpg", 0),
        sized("9 lives.xyz", 5 << 30),
        item("Archive", Folder, None),
        sized("_x.XYZ", 1),
        sized("Bean", 2),
    ];
    let by_type = divided(&items, SortBy::Type, SortOrder::default());
    let kinds: Vec<_> = by_type.iter().map(|(common, names)| (common.clone(), names.len())).collect();
    let ending = |text: &str| Common::Ending(text.into());
    assert_eq!(
        kinds,
        [(Common::Kind(Kind::Folder), 1), (Common::Kind(Kind::Image), 2), (ending(""), 1), (ending("XYZ"), 2)]
    );

    let titles = |by, order| divided(&items, by, order).into_iter().map(|(common, _)| common).collect::<Vec<_>>();
    let sizes = [SizeStep::Huge, SizeStep::Small, SizeStep::Tiny, SizeStep::Empty].map(Common::Size);
    let folders = [Common::Kind(Kind::Folder)];
    assert_eq!(titles(SortBy::Size, SortOrder::default()), [&folders[..], &sizes[..]].concat());
    // The smallest first, and the folders stay on top.
    let turned: Vec<_> = sizes.iter().rev().cloned().collect();
    let order = SortOrder { by: SortBy::Size, ..SortOrder::default() };
    assert_eq!(titles(SortBy::Size, order), [&folders[..], &turned[..]].concat());

    let letters = ['#', '0', 'A', 'B', 'É'].map(Common::Letter);
    assert_eq!(titles(SortBy::Name, SortOrder::default()), letters);
    let order = SortOrder { descending: true, ..SortOrder::default() };
    assert_eq!(titles(SortBy::Name, order), letters.iter().rev().cloned().collect::<Vec<_>>());
}

#[test]
fn a_folded_group_keeps_only_its_title() {
    let group = |letter, items| Group { common: Common::Letter(letter), items, is_folded: false };
    let mut groups = [group('A', 2), group('B', 1), group('C', 3)];
    let mut visible = vec![5, 4, 3, 2, 1, 0];
    fold(&mut groups, &mut visible, &[Common::Letter('A'), Common::Letter('Z')]);
    assert_eq!(visible, [3, 2, 1, 0]);
    assert_eq!(groups.each_ref().map(|group| (group.items, group.rows())), [(2, 0), (1, 1), (3, 3)]);
    let mut visible = vec![5, 4, 3, 2, 1, 0];
    fold(&mut groups, &mut visible, &[Common::Letter('B')]);
    assert_eq!(visible, [5, 4, 2, 1, 0]);
}

#[test]
fn the_calendar_knows_leap_years() {
    assert_eq!(calendar(0), (1970, 1, 1));
    assert_eq!(calendar(11_016), (2000, 2, 29));
    assert_eq!(calendar(-1), (1969, 12, 31));
}
