use super::super::{Task, test_place::Place};

#[test]
fn files_go_to_new_folders_without_a_question_and_undo_brings_all_back() {
    let place = Place::new();
    let from = ["a.txt", "a (2).txt", "b.txt"].map(|name| place.file(&format!("in/{name}"), name));
    place.file("out/a.txt", "old");
    place.file("wall", "a file");
    let [a, a2, b] = from;
    let files = [
        (a, place.path("out/a.txt")),
        (a2, place.path("out/a (2).txt")),
        (b.clone(), place.path("new/2026/b.txt")),
        (b, place.path("wall/b.txt")),
    ];
    let ran = place.run(Task::Sort(files[..3].to_vec()));
    assert_eq!((ran.summary.done, ran.summary.failed), (3, 0));
    let sorted = place.tree("out");
    assert_eq!(sorted.len(), 3);
    // Nothing was replaced, and nothing is lost.
    assert!(sorted.contains(&"a.txt=old".into()));
    assert!(
        sorted.iter().any(|file| file.ends_with("=a.txt")) && sorted.iter().any(|file| file.ends_with("=a (2).txt"))
    );
    assert_eq!(place.tree("new"), ["2026/", "2026/b.txt=b.txt"]);
    let failure = place.run(Task::Sort(files[3..].to_vec())).failures.remove(0);
    // The file itself is named, so that it can be tried again.
    assert_eq!((failure.path, failure.code), (files[3].0.clone(), "name_taken"));

    place.run(Task::Undo(None));
    assert_eq!(place.tree("in"), ["a (2).txt=a (2).txt", "a.txt=a.txt", "b.txt=b.txt"]);
    assert_eq!(place.tree("out"), ["a.txt=old"]);
    assert!(!place.path("new").exists());
}
