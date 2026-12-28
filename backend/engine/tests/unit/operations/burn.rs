use super::{test_place::Place, *};

fn place() -> Place {
    let mut place = Place::new();
    place.operations.burn_folder = Some(place.folder("waiting"));
    place
}

#[test]
fn files_for_a_disc_are_copied_and_can_be_taken_back() {
    let place = place();
    let (file, folder) = (place.file("a.txt", "a"), place.folder("photos"));
    place.file("photos/b.txt", "b");
    let summary = place.run(Task::Burn(vec![file, folder])).summary;
    assert_eq!((summary.done, summary.failed), (2, 0));
    assert_eq!(place.tree("waiting"), ["a.txt=a", "photos/", "photos/b.txt=b"]);
    assert_eq!(place.read("a.txt"), "a");
    place.run(Task::Undo(None));
    assert!(place.tree("waiting").is_empty());
}

#[test]
fn what_waits_already_is_not_copied_beside_itself() {
    let place = place();
    let there = place.file("waiting/a.txt", "a");
    assert_eq!(place.run(Task::Burn(vec![there])).summary.done, 1);
    assert_eq!(place.tree("waiting"), ["a.txt=a"]);
    // The same file once more, after the window of Windows was closed without writing.
    let summary = place.run(Task::Burn(vec![place.file("a.txt", "a")])).summary;
    println!("{summary:?}");
    assert_eq!(place.tree("waiting"), ["a.txt=a"]);
    assert!(summary.done + summary.identical > 0);
}

#[test]
fn without_the_folder_of_windows_nothing_is_copied() {
    let mut place = place();
    place.operations.burn_folder = Some(place.path("gone"));
    let file = place.file("a.txt", "a");
    let summary = place.run(Task::Burn(vec![file])).summary;
    assert_eq!((summary.done, summary.problem), (0, Some("not_found")));
}
