use std::time::{Duration, UNIX_EPOCH};

use super::*;

fn copies(files: &[(&str, Option<u64>)]) -> Copies {
    let file = |(path, days): &(&str, Option<u64>)| FileCopy {
        path: path.into(),
        modified: days.map(|days| UNIX_EPOCH + Duration::from_secs(days * 86_400)),
    };
    Copies::new(10, files.iter().map(file).collect()).unwrap()
}

fn going(copies: &Copies) -> Vec<bool> {
    copies.files().map(|(_, goes)| goes).collect()
}

#[test]
fn every_rule_keeps_exactly_one() {
    let mut all = copies(&[(r"C:\a\b\1", Some(3)), (r"C:\b\2", Some(1)), (r"C:\c\d\3", None)]);
    let mut choose = |keep| {
        all.choose(keep);
        (going(&all), all.freed())
    };
    assert_eq!(choose(Keep::Newest), (vec![false, true, true], 20));
    assert_eq!(choose(Keep::Oldest), (vec![true, false, true], 20));
    assert_eq!(choose(Keep::ShortestPath), (vec![true, false, true], 20));
    assert_eq!(choose(Keep::All), (vec![false; 3], 0));
    // Without any dates, and with equal ones, still one stays.
    for days in [None, Some(5)] {
        for keep in [Keep::Newest, Keep::Oldest, Keep::ShortestPath] {
            let mut same = copies(&[(r"C:\1", days), (r"C:\2", days)]);
            same.choose(keep);
            assert_eq!(going(&same), [false, true]);
        }
    }
}

#[test]
fn the_last_one_cannot_be_chosen_to_go() {
    let mut all = copies(&[("a", None), ("b", None)]);
    assert!(all.to_remove().is_none());
    assert!(all.set(0, true) && !all.set(1, true) && !all.set(9, true));
    assert_eq!(all.to_remove(), Some(("b".into(), vec!["a".into()])));
    assert!(all.set(0, false) && all.set(1, true));
    assert_eq!((all.freed(), all.wasted()), (10, 10));
}

#[test]
fn files_that_are_gone_leave_and_one_still_stays() {
    let mut all = copies(&[("a", None), ("b", None), ("c", None)]);
    all.choose(Keep::ShortestPath);
    let left = all.clone().without(|path| path.as_os_str() == "a").unwrap();
    // The one that was kept is gone, so nothing is chosen any more.
    assert_eq!(going(&left), [false, false]);
    assert!(all.without(|path| path.as_os_str() != "a").is_none());
}

#[test]
fn one_file_listed_twice_is_no_copy() {
    let file = FileCopy { path: "a".into(), modified: None };
    assert!(Copies::new(1, vec![file.clone(), file]).is_none());
}

#[test]
fn only_what_is_the_same_stays_together() {
    let mut groups = same(vec![1, 2, 11, 5, 21], |number| (*number != 5).then_some(number % 10));
    groups.iter_mut().for_each(|group| group.sort_unstable());
    assert_eq!(groups, [[1, 11, 21]]);
}
