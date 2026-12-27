use std::{fs, path::PathBuf};

use backend_core::operations::compare::{Difference, Side};

use super::*;
use crate::operations::{
    Task,
    test_place::{Place, all},
};
use backend_core::operations::conflicts::Answer;

fn compare(place: &Place, by: By) -> Compared {
    let running = Compare.folders(place.path("l"), place.path("r"), by).unwrap();
    loop {
        match running.next_blocking().unwrap() {
            Comparing::Done(done) => return done,
            Comparing::Failed { code, .. } => panic!("{code}"),
            _ => {}
        }
    }
}

fn differences(place: &Place, by: By) -> Vec<(PathBuf, Difference)> {
    compare(place, by).pairs.into_iter().map(|pair| (pair.path, pair.difference)).collect()
}

/// Gives the file on the right the date of the one on the left.
fn same_date(place: &Place, name: &str) {
    let date = fs::metadata(place.path(&format!("l/{name}"))).unwrap().modified().unwrap();
    fs::File::options().write(true).open(place.path(&format!("r/{name}"))).unwrap().set_modified(date).unwrap();
}

#[test]
fn content_finds_what_size_and_date_do_not() {
    let place = Place::new();
    for (name, text) in
        [("l/same", "one"), ("r/same", "one"), ("l/other", "one"), ("r/other", "two"), ("l/in/new", "x")]
    {
        place.file(name, text);
    }
    same_date(&place, "same");
    same_date(&place, "other");
    let only = ("in".into(), Difference::Only(Side::Left));
    let is_same = |name: &str| (name.into(), Difference::Same);
    assert_eq!(differences(&place, By::Date), [only.clone(), is_same("other"), is_same("same")]);
    assert_eq!(differences(&place, By::Content), [only, ("other".into(), Difference::Different), is_same("same")]);
}

#[test]
fn a_file_nobody_can_read_is_unknown_and_not_different() {
    use std::os::windows::fs::OpenOptionsExt;
    let place = Place::new();
    let file = place.file("l/a", "one");
    place.file("r/a", "one");
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(file).unwrap();
    assert_eq!(differences(&place, By::Content), [("a".into(), Difference::Unknown)]);
    drop(held);
}

#[test]
fn differences_can_be_copied_across() {
    let place = Place::new();
    place.file("l/in/new", "new");
    place.file("l/a", "left");
    place.file("r/a", "right");
    let pair = |name: &str| (place.path(&format!("l/{name}")), place.path(&format!("r/{name}")));
    let task = Task::Again { items: vec![pair("in"), pair("a")], moving: false };
    let ran = place.run_with(task, all(Answer::Replace));
    // The file that is replaced is asked about.
    assert_eq!((ran.questions.len(), ran.summary.failed), (1, 0));
    assert!(differences(&place, By::Content).iter().all(|(_, difference)| *difference == Difference::Same));
}

#[test]
fn a_folder_that_is_gone_names_its_side() {
    let place = Place::new();
    place.folder("l");
    let running = Compare.folders(place.path("l"), place.path("r"), By::Name).unwrap();
    let mut last = None;
    while let Some(news) = running.next_blocking() {
        last = Some(news);
    }
    assert_eq!(last, Some(Comparing::Failed { side: 1, code: "not_found" }));
}

#[test]
fn two_texts_stand_side_by_side() {
    let place = Place::new();
    let texts = |left: &str, right: &str| {
        let (left, right) = (place.file("left", left), place.file("right", right));
        Compare.texts(left, right).unwrap().next_blocking().unwrap()
    };
    let found = texts("a\r\nb\r\nc", "a\nx\nc\n").unwrap();
    assert_eq!(found.left[..3], ["a", "b", "c"]);
    let same: Vec<bool> = found.rows.iter().take(3).map(|row| row.is_same).collect();
    assert_eq!(same, [true, false, true]);
    assert_eq!(texts("a", "ab\0\0\0\u{1}cd\0\0"), Err("not_text"));
    fs::write(place.path("left"), vec![b'a'; LARGEST_TEXT as usize + 1]).unwrap();
    assert_eq!(Compare.texts(place.path("left"), place.path("right")).unwrap().next_blocking(), Some(Err("too_large")));
}
