use std::{fs, os::windows::fs::OpenOptionsExt, path::PathBuf, time::Instant};

use super::super::{Reply, Task, test_place::Place};

fn many(place: &Place, pairs: &[(&str, &str)]) -> Task {
    Task::RenameMany(pairs.iter().map(|(from, to)| (place.path(from), (*to).to_owned())).collect())
}

fn held(path: &PathBuf) -> fs::File {
    fs::OpenOptions::new().read(true).share_mode(0).open(path).unwrap()
}

const PAIRS: [(&str, &str); 6] =
    [("in/a", "b"), ("in/b", "a"), ("in/c", "d"), ("in/d", "e"), ("in/x.txt", "X.txt"), ("in/sub", "folder")];

fn filled() -> Place {
    let place = Place::new();
    for name in ["a", "b", "c", "d", "x.txt", "sub/inside", "other"] {
        place.file(&format!("in/{name}"), name);
    }
    place
}

const AFTER: [&str; 8] =
    ["X.txt=x.txt", "a=b", "b=a", "d=c", "e=d", "folder/", "folder/inside=sub/inside", "other=other"];

#[test]
fn swaps_chains_and_capitals_are_one_step_of_undo() {
    let place = filled();
    let before = place.tree("in");
    let ran = place.run(many(&place, &PAIRS));
    assert_eq!((ran.summary.done, ran.summary.problem), (6, None));
    assert_eq!(place.tree("in"), AFTER);
    assert_eq!(place.history().entries.len(), 1);
    for _ in 0..2 {
        assert_eq!(place.run(Task::Undo(None)).summary.done, 6);
        assert_eq!(place.tree("in"), before);
        assert_eq!(place.run(Task::Redo(None)).summary.done, 6);
        assert_eq!(place.tree("in"), AFTER);
    }
}

#[test]
fn one_clash_stops_everything_before_the_first_name_changes() {
    let place = filled();
    let before = place.tree("in");
    let ran = place.run(many(&place, &[("in/a", "new"), ("in/b", "OTHER"), ("in/gone", "y"), ("in/c", "z?")]));
    assert_eq!((ran.summary.done, ran.summary.problem), (0, Some("names_clash")));
    let codes: Vec<_> = ran.failures.iter().map(|failure| failure.code).collect();
    assert_eq!(codes, ["name_taken", "not_found", "forbidden_character"]);
    assert_eq!(place.tree("in"), before);
    assert!(place.history().entries.is_empty());
}

#[test]
fn a_busy_file_leaves_its_whole_circle_as_it_was_and_the_rest_goes_on() {
    let place = filled();
    let busy = held(&place.path("in/b"));
    let ran = place.run(many(&place, &PAIRS));
    drop(busy);
    assert_eq!((ran.summary.done, ran.summary.failed), (4, 2));
    assert!(ran.failures.iter().all(|failure| failure.code == "in_use"));
    let swapped = ["a=a", "b=b"];
    assert!(swapped.iter().all(|file| place.tree("in").contains(&(*file).to_owned())), "{:?}", place.tree("in"));
    // Trying again does only what is left, and undo of both leads back to the start.
    let again = super::super::retry(&many(&place, &PAIRS), &ran.failures).unwrap();
    assert_eq!(place.run(again).summary.done, 2);
    assert_eq!(place.tree("in"), AFTER);
    place.run(Task::Undo(None));
    place.run(Task::Undo(None));
    assert_eq!(place.tree("in"), filled().tree("in"));
}

#[test]
fn undo_that_stops_halfway_can_be_repeated() {
    let place = filled();
    place.run(many(&place, &PAIRS));
    let busy = held(&place.path("in/a"));
    let ran = place.run(Task::Undo(None));
    drop(busy);
    assert_eq!((ran.summary.done, ran.summary.failed), (4, 2));
    assert_eq!(place.run(Task::Undo(None)).summary.done, 2);
    assert_eq!(place.tree("in"), filled().tree("in"));
}

#[test]
fn undo_never_writes_over_a_new_file_and_goes_on_without_a_deleted_one() {
    let place = filled();
    place.run(many(&place, &PAIRS));
    // "c" became "d" and "d" became "e". Now there is a new "c", and the old "b" is gone.
    place.file("in/c", "new");
    fs::remove_file(place.path("in/a")).unwrap();
    let ran = place.run_with(Task::Undo(None), |_| Reply::No);
    let now = place.tree("in");
    assert!(now.contains(&"c=new".to_owned()) && now.contains(&"a=a".to_owned()), "{now:?}");
    assert!(now.contains(&"e=d".to_owned()) && now.contains(&"d=c".to_owned()), "{now:?}");
    assert!(ran.failures.iter().any(|failure| failure.code == "already_exists"), "{:?}", ran.failures);
    // The chain is still there to undo once the name is free.
    fs::remove_file(place.path("in/c")).unwrap();
    assert_eq!(place.run(Task::Undo(None)).summary.done, 2);
    assert_eq!((place.read("in/c"), place.read("in/d")), ("c".into(), "d".into()));
}

#[test]
fn a_thousand_names_change_and_come_back_quickly() {
    let place = Place::new();
    let names: Vec<(String, String)> = (0..1000).map(|at| (format!("in/{at}"), format!("photo {at}"))).collect();
    names.iter().for_each(|(name, _)| drop(place.file(name, name)));
    let before = place.tree("in");
    let task = Task::RenameMany(names.iter().map(|(from, to)| (place.path(from), to.clone())).collect());
    let started = Instant::now();
    assert_eq!(place.run(task).summary.done, 1000);
    println!("renaming 1000 files took {:?}", started.elapsed());
    assert_eq!(place.run(Task::Undo(None)).summary.done, 1000);
    assert_eq!(place.tree("in"), before);
}

#[test]
fn a_circle_that_was_cut_off_can_be_undone_after_the_restart() {
    use backend_core::operations::{Step, journal};
    let mut place = filled();
    let rename = |from: &str, to: &str| Step::Rename { from: place.path(from), to: place.path(to) };
    // As it is when the app is killed after the first step: the last one was not saved yet.
    let steps = [rename("in/a", "in/a (2)"), rename("in/b", "in/a")];
    place
        .operations
        .store(|store| {
            let operation = journal::begin(store, journal::OperationKind::Rename)?;
            journal::plan(store, operation, &steps)
        })
        .unwrap();
    fs::rename(place.path("in/a"), place.path("in/a (2)")).unwrap();
    place.restart();
    assert_eq!(place.history().unfinished, 1);
    assert_eq!(place.run(Task::Undo(None)).summary.done, 1);
    assert_eq!(place.tree("in"), filled().tree("in"));
}
