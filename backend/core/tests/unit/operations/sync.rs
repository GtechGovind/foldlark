use std::time::{Duration, UNIX_EPOCH};

use super::{
    super::compare::{By, Entry, pairs},
    Action::*,
    *,
};
use Side::{Left, Right};

fn stamp(kind: ItemKind, size: u64, seconds: u64) -> Stamp {
    Stamp { kind, size, modified: Some(UNIX_EPOCH + Duration::from_secs(seconds)) }
}

/// Such as `a 1` for a file whose content was written at second 10, and `in/` for a folder.
fn side(entries: &str) -> Vec<Entry> {
    let entry = |text: &str| match text.split_once(' ') {
        Some((name, version)) => {
            let version: u64 = version.parse().unwrap();
            Entry { path: name.replace('/', "\\").into(), stamp: stamp(ItemKind::File, 1, version * 10) }
        }
        None => {
            Entry { path: text.trim_end_matches('/').replace('/', "\\").into(), stamp: stamp(ItemKind::Folder, 0, 0) }
        }
    };
    entries.split(", ").filter(|text| !text.is_empty()).map(entry).collect()
}

fn known(entries: &str) -> Vec<Known> {
    side(entries).into_iter().map(|one| Known { path: one.path, left: one.stamp, right: one.stamp }).collect()
}

fn both_sides(left: &str, right: &str) -> Vec<Pair> {
    pairs(side(left), side(right), By::Date, &mut |_, _| None)
}

fn planned(way: Way, left: &str, right: &str, before: &str) -> Vec<(String, Action)> {
    let changes = plan(way, both_sides(left, right), &known(before));
    changes.into_iter().map(|change| (change.path.to_str().unwrap().replace('\\', "/"), change.action)).collect()
}

fn one(way: Way, left: &str, right: &str, before: &str) -> Action {
    let all = planned(way, left, right, before);
    assert_eq!(all.len(), 1, "{all:?}");
    all[0].1
}

#[test]
fn two_ways_every_change_goes_to_the_other_side() {
    let two = |left, right, before| one(Way::Both, left, right, before);
    assert_eq!(two("a 1", "", ""), Copy(Right));
    assert_eq!(two("", "a 1", ""), Copy(Left));
    assert_eq!(two("a 2", "a 1", "a 1"), Replace(Right));
    assert_eq!(two("a 1", "a 2", "a 1"), Replace(Left));
    assert_eq!(two("a 1", "", "a 1"), Delete(Left));
    assert_eq!(two("", "a 1", "a 1"), Delete(Right));
    assert!(planned(Way::Both, "a 2", "a 2", "a 1").is_empty());
}

#[test]
fn when_both_sides_changed_the_user_is_asked() {
    let two = |left, right, before| one(Way::Both, left, right, before);
    assert_eq!(two("a 2", "a 3", "a 1"), Ask(Asks::BothChanged));
    // Before the first run nobody knows which one is right, even if one is newer.
    assert_eq!(two("a 2", "a 1", ""), Ask(Asks::BothChanged));
    assert_eq!(two("a 2", "", "a 1"), Ask(Asks::DeletedOn(Right)));
    assert_eq!(two("", "a 2", "a 1"), Ask(Asks::DeletedOn(Left)));
}

#[test]
fn one_way_the_right_side_becomes_like_the_left_one_but_newer_work_is_never_lost_silently() {
    let to_right = |left, right, before| one(Way::ToRight, left, right, before);
    assert_eq!(to_right("a 1", "", ""), Copy(Right));
    assert_eq!(to_right("a 2", "a 1", ""), Replace(Right));
    assert_eq!(to_right("a 1", "a 2", ""), Ask(Asks::TargetNewer));
    assert_eq!(to_right("a 3", "a 2", "a 1"), Ask(Asks::BothChanged));
    assert_eq!(to_right("a 1", "a 1, b 1", ""), Delete(Right));
    assert_eq!(to_right("a 1", "a 1, b 2", "a 1, b 1"), Ask(Asks::DeletedOn(Left)));
}

#[test]
fn an_empty_side_stops_everything_unless_it_is_the_first_time() {
    let check = |way, left, right, before| check(way, &both_sides(left, right), &known(before));
    assert_eq!(check(Way::Both, "a 1", "", "a 1"), Err(Stop::Empty(Right)));
    assert_eq!(check(Way::Both, "", "a 1", "a 1"), Err(Stop::Empty(Left)));
    assert_eq!(check(Way::ToRight, "", "a 1", ""), Err(Stop::Empty(Left)));
    assert_eq!(check(Way::ToRight, "a 1", "", "a 1"), Err(Stop::Empty(Right)));
    for way in [Way::Both, Way::ToRight] {
        assert_eq!(check(way, "a 1", "", ""), Ok(()));
        assert_eq!(check(way, "", "", "a 1"), Ok(()));
    }
}

#[test]
fn a_folder_stays_while_something_in_it_is_needed() {
    // The right side deleted the folder, and the left side put a new file into it.
    let all = planned(Way::Both, "in/, in/a 1, in/new 1", "b 1", "in/, in/a 1");
    let expected = [("b", Copy(Left)), ("in", Copy(Right)), ("in/a", Delete(Left)), ("in/new", Copy(Right))];
    assert_eq!(all, expected.map(|(path, action)| (path.to_owned(), action)));
    let all = planned(Way::Both, "in/, in/a 1", "b 1", "in/, in/a 1");
    assert_eq!(all[1..], [("in".to_owned(), Delete(Left)), ("in/a".to_owned(), Delete(Left))]);
}

#[test]
fn a_file_and_a_folder_of_one_name_are_asked_about_once() {
    assert_eq!(planned(Way::Both, "a 1", "a/, a/b 1", ""), [("a".to_owned(), Ask(Asks::BothChanged))]);
}

#[test]
fn a_choice_takes_along_what_depends_on_it() {
    let new = || plan(Way::Both, both_sides("in/, in/a 1, in/b 1", ""), &[]);
    let actions = |changes: &[Change]| changes.iter().map(|change| change.action).collect::<Vec<_>>();
    let mut changes = new();
    choose(&mut changes, 0, None);
    assert_eq!(actions(&changes), [Leave; 3]);
    // One file needs its folder.
    choose(&mut changes, 1, Some(Left));
    assert_eq!(actions(&changes), [Copy(Right), Copy(Right), Leave]);
    // The other side is right: all of it goes.
    choose(&mut changes, 0, Some(Right));
    assert_eq!(actions(&changes), [Delete(Left); 3]);
    // One file stays, so its folder does too.
    choose(&mut changes, 2, None);
    assert_eq!(actions(&changes), [Leave, Delete(Left), Leave]);
    assert_eq!(sum(&changes), Sum { deleted: 1, ..Sum::default() });
    choose(&mut changes, 9, None);
}

#[test]
fn the_sum_counts_what_will_happen() {
    let changes = plan(Way::Both, both_sides("new 1, a 2, c 2", "a 1, gone 1, c 3"), &known("a 1, gone 1, c 1"));
    assert_eq!(sum(&changes), Sum { copied: 1, replaced: 1, deleted: 1, asked: 1, bytes: 2 });
}
