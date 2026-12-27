use super::super::{Task, test_place::Place};

#[test]
fn a_saved_file_never_replaces_another_and_can_be_undone() {
    let place = Place::new();
    place.file("in/list.md5", "old");
    let save = || Task::Save { inside: place.path("in"), name: "list.md5".into(), content: b"new".to_vec() };
    let ran = place.run(save());
    assert_eq!((ran.summary.done, ran.summary.made), (1, Some(place.path("in/list (2).md5"))));
    assert_eq!(place.tree("in"), ["list (2).md5=new", "list.md5=old"]);
    assert_eq!(place.run(Task::Undo(None)).summary.done, 1);
    assert_eq!(place.tree("in"), ["list.md5=old"]);

    let lost = Task::Save { inside: place.path("gone"), name: "a".into(), content: Vec::new() };
    assert_eq!(place.run(lost).summary.done, 0);
    assert!(!place.path("gone").exists());
}
