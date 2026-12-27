use std::time::UNIX_EPOCH;

use super::*;

pub fn file(path: &str, size: u64, seconds: u64) -> Entry {
    let modified = Some(UNIX_EPOCH + Duration::from_secs(seconds));
    Entry { path: path.into(), stamp: Stamp { kind: ItemKind::File, size, modified } }
}

pub fn folder(path: &str) -> Entry {
    Entry { path: path.into(), stamp: Stamp { kind: ItemKind::Folder, size: 0, modified: None } }
}

fn differences(left: Vec<Entry>, right: Vec<Entry>, by: By) -> Vec<Difference> {
    pairs(left, right, by, &mut |_, _| Some(false)).into_iter().map(|pair| pair.difference).collect()
}

#[test]
fn two_seconds_are_no_difference_and_three_are() {
    let day = 86_400;
    let compare = |seconds| differences(vec![file("a", 1, day)], vec![file("a", 1, seconds)], By::Date)[0];
    assert_eq!([day - 2, day, day + 2].map(compare), [Difference::Same; 3]);
    assert_eq!(compare(day - 3), Difference::Newer(Side::Left));
    assert_eq!(compare(day + 3), Difference::Newer(Side::Right));
}

#[test]
fn each_way_to_compare_looks_at_its_own_facts() {
    let of =
        |by| differences(vec![file("a", 1, 100), file("b", 1, 100)], vec![file("A", 1, 200), file("b", 2, 100)], by);
    assert_eq!(of(By::Name), [Difference::Same; 2]);
    assert_eq!(of(By::Size), [Difference::Same, Difference::Different]);
    assert_eq!(of(By::Date), [Difference::Newer(Side::Right), Difference::Different]);
    assert_eq!(of(By::Content), [Difference::Newer(Side::Right), Difference::Different]);
    // Only files of one size are read, and one that cannot be read is no difference.
    let mut asked = Vec::new();
    let mut ask = |path: &Path, _| {
        asked.push(path.to_owned());
        None
    };
    let found =
        pairs(vec![file("a", 1, 1), file("b", 1, 1)], vec![file("a", 1, 1), file("b", 2, 1)], By::Content, &mut ask);
    assert_eq!(found[0].difference, Difference::Unknown);
    assert_eq!(asked, [Path::new("a")]);
}

#[test]
fn a_folder_of_one_side_stands_for_all_in_it() {
    let left =
        vec![folder("in"), file(r"in\a", 1, 1), folder(r"in\deep"), file(r"in\deep\b", 1, 1), file("inner", 1, 1)];
    let right = vec![folder("both"), file(r"both\c", 1, 1)];
    let all = pairs(left, right, By::Date, &mut |_, _| None);
    assert_eq!(all.len(), 7);
    let short: Vec<_> = without_inner(all).into_iter().map(|pair| (pair.path, pair.difference)).collect();
    let only = |path: &str, side| (path.into(), Difference::Only(side));
    assert_eq!(short, [only("both", Side::Right), only("in", Side::Left), only("inner", Side::Left)]);
}

#[test]
fn a_file_and_a_folder_of_one_name_are_different() {
    assert_eq!(differences(vec![file("a", 1, 1)], vec![folder("a")], By::Name), [Difference::Different]);
    assert_eq!(differences(vec![folder("a")], vec![folder("A")], By::Content), [Difference::Same]);
}
