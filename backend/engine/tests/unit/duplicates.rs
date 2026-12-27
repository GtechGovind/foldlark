use std::{fs, path::Path};

use backend_core::operations::{duplicates::Keep, journal::OperationKind};

use super::*;
use crate::operations::{
    Question, Reply, Task,
    test_place::{Place, all},
};
use backend_core::operations::conflicts::Answer;

fn find(folder: &Path) -> (Vec<Copies>, LeftOut) {
    let running = Duplicates.find(folder.to_owned()).unwrap();
    loop {
        match running.next_blocking() {
            Some(Finding::Found { copies, left_out }) => return (copies, left_out),
            Some(_) => {}
            None => panic!("the search ended without an answer"),
        }
    }
}

fn names(copies: &Copies) -> Vec<String> {
    copies.files().map(|(file, _)| file.path.file_name().unwrap().to_str().unwrap().to_owned()).collect()
}

#[test]
fn only_the_same_content_counts_and_what_wastes_most_comes_first() {
    let place = Place::new();
    place.file("in/a", "one");
    place.file("in/deep/b", "one");
    place.file("in/other", "two");
    place.file("in/empty1", "");
    place.file("in/empty2", "");
    // These differ only in the middle, where a quick look does not reach.
    let long = |middle: &str| format!("{}{middle}{}", "x".repeat(200_000), "x".repeat(200_000));
    for (name, middle) in [("1", "a"), ("2", "a"), ("3", "b")] {
        place.file(&format!("in/long{name}"), &long(middle));
    }
    let (found, left_out) = find(&place.path("in"));
    assert_eq!(found.iter().map(names).collect::<Vec<_>>(), [vec!["long1", "long2"], vec!["a", "b"]]);
    assert_eq!((found[0].size, found[0].wasted(), left_out), (400_001, 400_001, LeftOut::default()));
}

#[test]
fn a_hard_link_is_no_copy_and_a_link_to_a_folder_is_not_followed() {
    let place = Place::new();
    let file = place.file("in/a", "same");
    fs::hard_link(&file, place.path("in/b")).unwrap();
    assert_eq!(find(&place.path("in")).0, []);
    // Two real files are copies, whatever else is a link.
    place.file("in/c", "same");
    place.file("in/d", "same");
    assert_eq!(names(&find(&place.path("in")).0[0]), ["c", "d"]);
    // A link between folders needs no rights.
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(place.path("in/loop"))
        .arg(place.path("in"))
        .output();
    assert!(made.unwrap().status.success());
    assert_eq!(names(&find(&place.path("in")).0[0]), ["c", "d"]);
    fs::remove_dir(place.path("in/loop")).unwrap();
}

#[test]
fn a_file_that_cannot_be_read_is_counted_and_dropping_stops_the_search() {
    use std::os::windows::fs::OpenOptionsExt;
    let place = Place::new();
    let file = place.file("in/a", "same");
    place.file("in/b", "same");
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(file).unwrap();
    let (found, left_out) = find(&place.path("in"));
    assert_eq!((found, left_out.unreadable), (vec![], 1));
    drop(held);
    drop(Duplicates.find(place.path("in")).unwrap());
    assert_eq!(find(&place.path("gone")).1.unreadable, 1);
}

#[test]
fn copies_go_after_a_question_and_the_kept_one_stays() {
    let place = Place::new();
    for name in ["in/a", "in/b", "in/c"] {
        place.file(name, "same");
    }
    let mut copies = find(&place.path("in")).0.remove(0);
    copies.choose(Keep::ShortestPath);
    let task = Task::DeleteCopies { copies: vec![copies.to_remove().unwrap()], forever: false };
    let ran = place.run_with(task.clone(), |_| Reply::No);
    assert!(matches!(ran.questions[..], [Question::Delete(_)]), "{:?}", ran.questions);
    assert_eq!(place.tree("in").len(), 3);
    let ran = place.run_with(task, all(Answer::Skip));
    assert_eq!((ran.summary.done, ran.summary.failed), (2, 0));
    assert_eq!(place.tree("in"), ["a=same"]);
    let left = Duplicates.still_there(vec![copies]).unwrap().next_blocking().unwrap();
    assert_eq!(left, []);
    assert_eq!(place.history().entries[0].kind, OperationKind::Delete);
}

#[test]
fn whatever_changed_since_the_search_stays() {
    let place = Place::new();
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|name| place.file(&format!("in/{name}"), "same"));
    fs::write(&b, "diff").unwrap();
    fs::remove_file(&c).unwrap();
    fs::hard_link(&a, &c).unwrap();
    let ran = place.run_with(
        Task::DeleteCopies { copies: vec![(a.clone(), vec![b, c, d.clone()])], forever: false },
        all(Answer::Skip),
    );
    let codes: Vec<_> = ran.failures.iter().map(|failure| failure.code).collect();
    assert_eq!((codes, ran.summary.done), (vec!["not_same", "not_same"], 1));
    assert_eq!(place.tree("in"), ["a=same", "b=diff", "c=same"]);

    // The one that should stay is gone, is the file itself, or should go as well.
    let e = place.file("in/e", "same");
    let gone = place.path("in/gone");
    for copies in [
        vec![(gone, vec![e.clone()])],
        vec![(e.clone(), vec![e.clone()])],
        vec![(a.clone(), vec![e.clone()]), (e.clone(), vec![a.clone()])],
    ] {
        let ran = place.run_with(Task::DeleteCopies { copies, forever: false }, all(Answer::Skip));
        assert_eq!(ran.summary.done, 0);
        assert!(!ran.failures.is_empty() && a.exists() && e.exists());
    }
}
