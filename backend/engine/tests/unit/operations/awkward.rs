//! Everything that is hard about files at once, and places that are not there.

#[path = "../../../../../tests/fixtures/awkward.rs"]
mod builder;

use std::fs;

use super::{
    test_place::{Place, Ran, all},
    *,
};
use backend_core::operations::conflicts::Answer;
use builder::{Awkward, plain};

/// Windows' copy engine reads a name with a dot or space at the end as another name. So such items are refused with a
/// reason, before anything starts.
fn is_refused(file: &Path) -> bool {
    file.to_str().unwrap().ends_with(['.', ' '])
}

/// Such a path is too long for Windows' copy engine as a target. The copy then says that it is not whole.
fn is_deep(file: &Path) -> bool {
    file.ends_with("at the end.txt")
}

/// Only the locked folder and the file in use may fail.
fn is_expected(failures: &[Failure]) -> bool {
    !failures.is_empty() && failures.iter().all(|failure| ["access_denied", "in_use"].contains(&failure.code))
}

#[test]
fn an_awkward_folder_is_copied_and_only_what_cannot_be_read_is_listed() {
    let place = Place::new();
    let awkward = Awkward::build(&place.path("from"));
    let before = awkward.names();
    let to = place.folder("to");
    let ran = place.run_with(Task::Copy { items: vec![place.path("from")], to: to.clone() }, all(Answer::KeepBoth));
    // Windows copies a folder as one item and tells one reason for it.
    assert!(is_expected(&ran.failures), "{:?}", ran.failures);
    let copy = fs::canonicalize(&to).unwrap().join("from");
    for (file, text) in awkward.files.iter().filter(|(file, _)| !is_refused(file) && !is_deep(file)) {
        // Windows takes a space at the start of a name away when it copies the whole folder.
        let copied = copy.join(file.strip_prefix(&awkward.root).unwrap().to_str().unwrap().trim_start());
        assert_eq!(fs::read_to_string(&copied).ok().as_ref(), Some(text), "{copied:?}");
        assert_eq!(&fs::read_to_string(file).unwrap(), text);
    }
    // Windows may go around the circle once, but not on and on, and never writes through it.
    assert!(fs::read_dir(&copy).unwrap().count() <= 2 * before.len());
    assert_eq!(awkward.names(), before);
}

#[test]
fn an_awkward_folder_is_deleted_but_never_through_its_links() {
    let place = Place::new();
    let outside = place.file("outside/keep.txt", "keep");
    let awkward = Awkward::build(&place.path("from"));
    let link = awkward.root.join("way out");
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J", &plain(&link), &plain(outside.parent().unwrap())])
        .output()
        .unwrap();
    assert!(made.status.success());
    let items = vec![place.path("from")];
    let ran = place.run_with(Task::Delete { items, forever: true, ask: false }, |_| Reply::Yes);
    assert!(is_expected(&ran.failures), "{:?}", ran.failures);
    assert_eq!(fs::read_to_string(outside).unwrap(), "keep");
    assert!(
        awkward.busy.exists() && awkward.files.iter().all(|(file, _)| file.exists() == is_refused(file)),
        "{:?}",
        awkward.names()
    );
}

#[test]
fn a_drive_or_network_that_is_not_there_costs_no_file() {
    let place = Place::new();
    let file = place.file("a.txt", "a");
    let gone =
        (b'D'..=b'Z').rev().map(|letter| format!("{}:\\", letter as char)).find(|root| !Path::new(root).exists());
    for to in [format!("{}inner", gone.unwrap()), r"\\no-such-server.invalid\share".into()] {
        for moving in [false, true] {
            let (items, to) = (vec![file.clone()], PathBuf::from(&to));
            let task = if moving { Task::Move { items, to } } else { Task::Copy { items, to } };
            let ran = place.run_with(task, |_| Reply::Yes);
            assert!(
                ran.summary.done == 0 && (ran.summary.problem.is_some() || !ran.failures.is_empty()),
                "moving {moving}"
            );
            assert_eq!(place.read("a.txt"), "a");
        }
    }
}

#[test]
fn every_awkward_file_is_copied_moved_and_deleted_or_refused_with_a_reason() {
    let place = Place::new();
    let awkward = Awkward::build(&place.path("from"));
    let files: Vec<_> = awkward.files.iter().map(|(file, _)| file.clone()).collect();
    let (refused, good): (Vec<_>, Vec<_>) = files.iter().cloned().partition(|file| is_refused(file));
    assert_eq!(refused.len(), 2);
    // Windows moves these two but does not copy or delete them alone: the name of a device, and one of 255 letters.
    let is_hard = |file: &Path| file.ends_with("CON") || file.file_name().unwrap().len() == 255;
    let check = |ran: Ran, hard: usize| {
        for failure in &ran.failures {
            let code = if is_refused(&failure.path) { "bad_name" } else { "failed" };
            assert!(failure.code == code && (code == "bad_name" || is_hard(&failure.path)), "{failure:?}");
        }
        assert_eq!((ran.summary.done, ran.failures.len()), (good.len() - hard, refused.len() + hard));
    };
    let copies = Task::Copy { items: files.clone(), to: place.folder("copies") };
    check(place.run_with(copies, all(Answer::KeepBoth)), 2);
    check(place.run_with(Task::Move { items: files.clone(), to: place.folder("moved") }, all(Answer::KeepBoth)), 0);
    assert!(files.iter().all(|file| file.exists() == is_refused(file)));
    let moved = fs::canonicalize(place.path("moved")).unwrap();
    let items: Vec<_> = good.iter().map(|file| moved.join(file.file_name().unwrap())).collect();
    let ran = place.run_with(Task::Delete { items, forever: true, ask: false }, |_| Reply::Yes);
    assert_eq!((ran.summary.done, ran.failures.len()), (good.len() - 2, 2));
    assert!(ran.failures.iter().all(|failure| is_hard(&failure.path)), "{:?}", ran.failures);
    assert_eq!(fs::read_dir(moved).unwrap().count(), 2);
}

#[test]
fn a_folder_with_a_name_that_windows_cannot_copy_is_never_called_done() {
    let place = Place::new();
    let from = place.file("from/good.txt", "good").parent().unwrap().to_owned();
    let odd = fs::canonicalize(&from).unwrap().join("odd.");
    fs::write(&odd, "odd").unwrap();
    let ran = place.run(Task::Copy { items: vec![from], to: place.folder("to") });
    assert!(!ran.failures.is_empty() || ran.summary.problem.is_some(), "{:?}", ran.summary);
    assert_eq!(fs::read_to_string(odd).unwrap(), "odd");
}

#[test]
fn a_folder_with_a_path_that_is_too_long_is_copied_whole_or_says_so() {
    let place = Place::new();
    let awkward = Awkward::build(&place.path("from"));
    let ran = place.run(Task::Copy { items: vec![awkward.root.join("deep")], to: place.folder("to") });
    let (file, text) = awkward.files.iter().find(|(file, _)| is_deep(file)).unwrap();
    let copied = fs::canonicalize(place.path("to")).unwrap().join(file.strip_prefix(&awkward.root).unwrap());
    let is_whole = fs::read_to_string(copied).is_ok_and(|copied| copied == *text);
    assert!(is_whole || !ran.failures.is_empty(), "{:?}", ran.summary);
}
