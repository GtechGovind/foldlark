//! The helper runs in this program, without admin rights and only on the test's own files.

use std::{
    ffi::OsStr,
    os::windows::io::{AsHandle, BorrowedHandle},
    sync::Arc,
    thread,
};

use plugin_admin_helper::{Places, run};
use plugin_api::{AdminHelper, do_one_job};

use super::*;
use crate::operations::{Event, test_place::Place};

/// A handle to this program. As a number it is always minus one, and has to be copied to become a real one.
fn myself() -> std::os::windows::io::OwnedHandle {
    // SAFETY: this number means "this program" and stays valid as long as it runs.
    unsafe { BorrowedHandle::borrow_raw(-1_isize as *mut _) }.as_handle().try_clone_to_owned().unwrap()
}

fn place() -> Place {
    let mut place = Place::new();
    let (root, own) = (place.root.clone(), std::env::current_exe().unwrap());
    let protected = ProtectedPlaces::default();
    let places = Arc::new(Places { protected, notes: root.join("notes") });
    let start = move |app: &Path, pipe: &OsStr| {
        let (pipe, app, places) = (pipe.to_str().unwrap().to_owned(), app.to_owned(), places.clone());
        thread::spawn(move || do_one_job(&pipe, &app, |work, app| run(work, app, &places)));
        Ok(myself().into())
    };
    place.operations.helper = Arc::new(AdminHelper::without_rights(own, start));
    place.operations.rights_notes = Some(root.join("notes"));
    place
}

fn asked(question: &Question) -> &AdminQuestion {
    match question {
        Question::Admin(question) => question,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_refused_copy_goes_on_with_admin_rights() {
    let place = place();
    let from = place.file("new.txt", "new");
    let to = place.file("to/new.txt", "old");
    let failure = |code| Failure { path: from.clone(), to: Some(to.clone()), code };
    let task = Task::Copy { items: vec![from.clone()], to: place.path("to") };
    assert_eq!(as_admin(&task, &[failure("in_use")]), None);
    // The helper does not write into archives.
    let packed = Failure { path: from.clone(), to: Some(place.path("to/a.zip/new.txt")), code: NEEDS_RIGHTS };
    assert_eq!(as_admin(&task, &[packed]), None);
    let task = as_admin(&task, &[failure("in_use"), failure(NEEDS_RIGHTS)]).unwrap();
    let ran = place.run_with(task, |_| Reply::Yes);
    let question = asked(&ran.questions[0]);
    assert_eq!((question.count, question.bytes, question.replaces), (1, 3, 1));
    assert_eq!((ran.summary.done, ran.summary.failed, ran.summary.problem), (1, 0, None));
    assert_eq!((place.read("to/new.txt"), place.read("new.txt")), ("new".into(), "new".into()));
    // Undo must not know of it, because it could not do it.
    assert!(place.history().entries.is_empty());
}

#[test]
fn no_means_that_nothing_happens() {
    let mut place = place();
    let file = place.file("file", "text");
    let task = Task::Admin(AdminTask::Delete(vec![file]));
    let ran = place.run_with(task.clone(), |_| Reply::No);
    assert_eq!(ran.summary, Default::default());
    // No to Windows.
    let own = std::env::current_exe().unwrap();
    let no = |_: &Path, _: &OsStr| Err(backend_system::shell::ShellError::Cancelled);
    place.operations.helper = Arc::new(AdminHelper::without_rights(own, no));
    let ran = place.run_with(task.clone(), |_| Reply::Yes);
    assert!(ran.summary.cancelled && ran.summary.problem.is_none() && ran.failures.is_empty());
    // And without the helper nobody is asked.
    place.operations.helper = Arc::new(AdminHelper::without_rights(place.path("none.exe"), no));
    let ran = place.run(task);
    assert_eq!(ran.summary.problem, Some("plugin_missing"));
    assert_eq!(place.read("file"), "text");
}

#[test]
fn what_changes_while_the_user_thinks_is_left_alone() {
    let place = place();
    let file = place.file("folder/file", "text");
    let ran = place.run_with(Task::Admin(AdminTask::Delete(vec![place.path("folder")])), |question| {
        assert_eq!(asked(question).count, 2);
        fs::write(&file, "newer work").unwrap();
        Reply::Yes
    });
    assert_eq!((ran.summary.problem, ran.summary.done), (Some("changed"), 0));
    assert_eq!(place.read("folder/file"), "newer work");
}

#[test]
fn new_things_and_names() {
    let place = place();
    let new = AdminTask::New { inside: place.root.clone(), name: "made".into(), kind: ItemKind::Folder };
    let ran = place.run_with(Task::Admin(new), |_| Reply::Yes);
    assert_eq!(ran.summary.made, Some(place.path("made")));
    let items = vec![(place.path("made"), place.path("renamed"))];
    let ran = place.run_with(Task::Admin(AdminTask::Carry { items, moving: true }), |_| Reply::Yes);
    assert_eq!(ran.summary.done, 1);
    assert!(place.path("renamed").is_dir() && !place.path("made").exists());
}

#[test]
fn folders_of_windows_and_other_pcs_are_refused_before_anybody_is_asked() {
    let place = place();
    let refused = |task, code| assert_eq!(place.run(Task::Admin(task)).summary.problem, Some(code));
    refused(AdminTask::TakeOwnership(r"C:\Windows\System32".into()), WINDOWS_FOLDER);
    refused(AdminTask::TakeOwnership(r"C:\PROGRA~1".into()), WINDOWS_FOLDER);
    refused(AdminTask::Delete(vec![r"C:\Users".into()]), WINDOWS_FOLDER);
    refused(AdminTask::Delete(vec![r"\\?\Volume{0}\x".into()]), NOT_LOCAL);
    refused(AdminTask::Delete(vec![place.path("missing")]), "not_found");
}

#[test]
fn taken_ownership_is_listed_and_goes_back() {
    let place = place();
    place.file("folder/file", "text");
    let folder = place.path("folder");
    let ran = place.run_with(Task::Admin(AdminTask::TakeOwnership(folder)), |_| Reply::Yes);
    assert_eq!((ran.summary.done, ran.summary.problem), (1, None));
    let taken = || place.operations.taken().unwrap().next_blocking().unwrap();
    let one = taken().pop().unwrap();
    assert!(one.path.ends_with("folder"));
    let ran = place.run_with(Task::Admin(AdminTask::GiveBack(one)), |_| Reply::Yes);
    assert_eq!((ran.summary.done, ran.summary.problem), (1, None));
    assert!(taken().is_empty());
}

#[test]
fn a_code_that_nobody_knows_is_not_passed_on() {
    assert_eq!((known("in_use"), known(r"C:\secret\name.txt")), ("in_use", "failed"));
}

#[test]
fn stopping_counts_as_cancelled() {
    let place = place();
    fs::File::create(place.path("large")).unwrap().set_len(4 << 30).unwrap();
    place.folder("to");
    let items = vec![(place.path("large"), place.path("to/large"))];
    let job = place.operations.start(Task::Admin(AdminTask::Carry { items, moving: false })).unwrap();
    let mut end = None;
    while let Some(event) = job.next_blocking() {
        match event {
            Event::Ask(_) => job.reply(Reply::Yes),
            Event::Progress(_) => job.stop(),
            Event::Finished(summary) => end = Some(summary),
            _ => {}
        }
    }
    let end = end.unwrap();
    assert!(end.cancelled && end.done == 0 && end.failed == 0);
    assert!(place.tree("to").is_empty());
}
