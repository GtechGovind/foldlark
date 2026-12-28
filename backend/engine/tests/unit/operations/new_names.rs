use std::fs;

use backend_core::operations::rename_rules::{PhotoDetail, Put, RenameStep};

use super::super::{Task, test_place::Place};
use super::*;

fn list(paths: impl IntoIterator<Item = ItemPath>) -> RenameList {
    let item = |path: ItemPath| {
        let changed = fs::metadata(&path).unwrap().modified().ok();
        ToRename { path, kind: ItemKind::File, changed }
    };
    let operations = super::super::test_place::operations_in(std::path::Path::new(""), false);
    operations.rename_list(paths.into_iter().map(item).collect())
}

fn names(list: &RenameList, steps: Vec<RenameStep>) -> NewNames {
    let running = list.preview(RenameRules { steps, with_ending: false }).unwrap();
    loop {
        if let NewNamesEvent::Names(names) = running.next_blocking().unwrap() {
            return names;
        }
    }
}

fn number(start: u32) -> RenameStep {
    RenameStep::Number { start, step: 1, digits: 1, place: Put::Whole }
}

#[test]
fn ten_thousand_new_names_are_there_while_typing() {
    let place = Place::new();
    let paths: Vec<_> = (0..10_000).map(|at| place.file(&format!("in/photo {at}.txt"), "")).collect();
    let list = list(paths);
    let started = Instant::now();
    let names = names(&list, vec![number(1)]);
    println!("took {:?}", started.elapsed());
    assert_eq!((names.lines.len(), names.changed, names.problems), (10_000, 10_000, 0));
    assert_eq!(names.lines[41].name.as_deref(), Some("42.txt"));
}

#[test]
fn clashes_show_before_and_changes_on_the_disk_are_seen() {
    let place = Place::new();
    let list = list(["1.txt", "2.txt", "3.txt"].map(|name| place.file(&format!("in/{name}"), name)));
    // Each one takes the name of the next.
    let new = names(&list, vec![number(2)]);
    assert_eq!((new.changed, new.problems), (3, 0));
    place.file("in/4.TXT", "came meanwhile");
    let new = names(&list, vec![number(2)]);
    assert_eq!((new.problems, new.lines[2].problem), (1, Some("name_taken")));
    let same = names(&list, vec![number(1)]);
    assert_eq!((same.changed, same.problems), (0, 0));
    assert!(list.changes(&same).is_empty());

    fs::remove_file(place.path("in/4.TXT")).unwrap();
    let new = names(&list, vec![number(2)]);
    assert_eq!(place.run(Task::RenameMany(list.changes(&new))).summary.done, 3);
    assert_eq!(place.tree("in"), ["2.txt=1.txt", "3.txt=2.txt", "4.txt=3.txt"]);
}

#[test]
fn a_file_without_photo_details_is_left_alone() {
    let place = Place::new();
    let list = list(["a.jpg", "b.txt"].map(|name| place.file(&format!("in/{name}"), "no picture")));
    let new = names(&list, vec![RenameStep::Photo { detail: PhotoDetail::Size, place: Put::End }]);
    assert!(new.lines.iter().all(|line| line.name.is_none()));
    assert_eq!((new.changed, new.problems), (0, 0));
    let bad = RenameStep::Replace { find: "(".into(), with: String::new(), regex: true, match_case: true };
    assert_eq!(names(&list, vec![number(1), bad]).bad_regex, Some(1));
}

#[test]
fn names_as_text_need_one_line_for_each_item() {
    let place = Place::new();
    let list = list(["1.txt", "2.txt"].map(|name| place.file(&format!("in/{name}"), name)));
    let names = |text: &str| match list.preview_text(text.into()).unwrap().next_blocking() {
        Some(NewNamesEvent::Names(names)) => names,
        other => panic!("{other:?}"),
    };
    for (text, count) in [("a.txt", 1), ("", 1), ("a.txt\nb.txt\nc.txt", 3)] {
        assert_eq!(names(text), NewNames { other_count: Some(count), ..NewNames::default() }, "{text}");
    }
    // The two names change places. An empty line at the end is no name.
    let new = names("2.txt\r\n1.txt\r\n");
    assert_eq!((new.changed, new.problems, new.other_count), (2, 0, None));
    let new = names("a.txt\n");
    assert_eq!((new.problems, new.lines[1].problem), (1, Some("empty_name")));
    let new = names("a.txt\nA.TXT");
    assert_eq!(new.problems, 2);
}
