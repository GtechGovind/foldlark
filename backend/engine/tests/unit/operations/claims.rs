use std::{fs, os::windows::fs::OpenOptionsExt};

use backend_core::{operations::conflicts::Answer, store::sync::Folders};

use super::{
    super::{
        Event, Job, Question,
        test_place::{Place, all},
    },
    *,
};

#[test]
fn a_job_waits_only_for_one_with_the_same_files() {
    let place = Place::new();
    let (item, other) = (place.file("from/a.txt", "new"), place.file("from/b.txt", "b"));
    place.file("to/a.txt", "old");
    let copy = Task::Copy { items: vec![item.clone()], to: place.path("to") };
    let same = Task::Move { items: vec![item.clone()], to: place.path("moved") };
    let free = Task::Copy { items: vec![other.clone()], to: place.path("to") };
    let missing = Task::Copy { items: vec![place.path("from/c.txt")], to: place.path("to") };
    // The case of letters and the way a path is written do not matter.
    let small = Task::Rename { item: item.to_str().unwrap().to_lowercase().into(), name: "c.txt".into() };
    let claims = |task: &Task| claims(task, &place.operations.archives);
    let shares = |one: &Task, other: &Task| claims(one).share_files(&claims(other));
    assert!(shares(&copy, &same) && shares(&same, &small) && shares(&copy, &small));
    assert!(!shares(&copy, &free) && !shares(&free, &same) && !shares(&copy, &missing));
    let inside =
        Task::New { inside: place.path("to/a.txt"), name: "x".into(), kind: backend_core::items::ItemKind::File };
    assert!(shares(&copy, &inside));
    assert!(shares(&copy, &Task::Undo(None)) && shares(&Task::EmptyRecycleBin(None), &free));
}

#[test]
fn two_jobs_on_one_file_run_one_after_the_other() {
    let place = Place::new();
    let from = place.path("from.bin");
    let content = vec![7_u8; 300 << 20];
    fs::write(&from, &content).unwrap();
    place.folder("to");
    let copying = place.operations.start(Task::Copy { items: vec![from.clone()], to: place.path("to") }).unwrap();
    while !matches!(copying.next_blocking(), Some(Event::Progress(now)) if now.bytes_done > 0) {}
    copying.pause(true);
    let renaming = place.operations.start(Task::Rename { item: from.clone(), name: "new.bin".into() }).unwrap();
    assert!(matches!(renaming.next_blocking(), Some(Event::Waiting)));
    // Another file does not wait.
    let other = place.file("b.txt", "b");
    assert_eq!(place.run(Task::Copy { items: vec![other], to: place.path("to") }).summary.done, 1);
    assert!(from.exists());
    copying.pause(false);
    while let Some(event) = copying.next_blocking() {
        assert!(!matches!(event, Event::Failed(_)));
    }
    while renaming.next_blocking().is_some() {}
    assert!(!from.exists() && place.path("new.bin").exists());
    assert!(fs::read(place.path("to/from.bin")).unwrap() == content);
}

#[test]
fn a_paused_copy_and_those_that_wait_behind_it_can_be_stopped_and_dropped() {
    let place = Place::new();
    let from = place.path("from.bin");
    fs::write(&from, vec![7_u8; 300 << 20]).unwrap();
    place.folder("to");
    let ends_cancelled = |job: &Job| {
        std::iter::from_fn(|| job.next_blocking())
            .any(|event| matches!(event, Event::Finished(summary) if summary.cancelled))
    };
    for dropped in [false, true] {
        let copying = place.operations.start(Task::Copy { items: vec![from.clone()], to: place.path("to") }).unwrap();
        while !matches!(copying.next_blocking(), Some(Event::Progress(now)) if now.bytes_done > 0) {}
        copying.pause(true);
        let rename = || place.operations.start(Task::Rename { item: from.clone(), name: "from.bin".into() }).unwrap();
        let waiting = [rename(), rename(), rename()];
        assert!(waiting.iter().all(|job| matches!(job.next_blocking(), Some(Event::Waiting))));
        // Long enough that every thread stands still.
        std::thread::sleep(std::time::Duration::from_millis(400));
        let [first, second, third] = waiting;
        second.stop();
        assert!(ends_cancelled(&second));
        if dropped {
            drop((third, copying));
        } else {
            third.stop();
            copying.stop();
            assert!(ends_cancelled(&third) && ends_cancelled(&copying));
        }
        // It gets its turn only when the others have really ended.
        while first.next_blocking().is_some() {}
        assert!(from.exists() && !place.path("to/from.bin").exists());
    }
}

#[test]
fn only_the_files_that_failed_are_tried_again() {
    let place = Place::new();
    for number in 0..30 {
        place.file(&format!("tree/{}/{number}.txt", number % 3), &number.to_string());
    }
    place.folder("to");
    let busy = fs::File::options().read(true).share_mode(0).open(place.path("tree/1/7.txt")).unwrap();
    let task = Task::Copy { items: vec![place.path("tree")], to: place.path("to") };
    let ran = place.run(task.clone());
    assert_eq!((ran.summary.done, ran.failures.len()), (0, 1));
    assert_eq!(ran.failures[0].path, place.path("tree/1/7.txt"));
    assert_eq!(ran.failures[0].to, Some(place.path("to/tree/1/7.txt")));
    drop(busy);
    let again = super::super::retry(&task, &ran.failures).unwrap();
    assert_eq!(place.run(again).summary.done, 1);
    assert_eq!(place.tree("tree"), place.tree("to/tree"));
    // Both parts can be taken back.
    place.run(Task::Undo(None));
    place.run_with(Task::Undo(None), |question| match question {
        Question::Conflict { .. } => all(Answer::Skip)(question),
        _ => super::super::Reply::Yes,
    });
    assert!(!place.path("to/tree").exists());
}

#[test]
fn archives_and_servers_are_shared_like_files_and_drives() {
    let place = Place::new();
    let archive = place.file("x.zip", "only its name matters");
    let file = place.file("a.txt", "a");
    let claims = |task: &Task| claims(task, &place.operations.archives);
    let copy = |item: &Path, to: &Path| Task::Copy { items: vec![item.into()], to: to.into() };
    // Every change writes the whole archive again.
    let (one, two) = (copy(&file, &archive.join("one")), copy(&place.path("b.txt"), &archive.join("two")));
    assert!(claims(&one).share_files(&claims(&two)));
    let out =
        Task::Extract { archives: vec![archive.clone()], to: place.path("to"), layout: super::super::Layout::Here };
    assert!(claims(&one).share_files(&claims(&out)));
    assert!(!claims(&out).share_files(&claims(&copy(&file, &place.path("other")))));

    let (up, down) = (copy(&file, Path::new(r"\\.\@One\")), copy(Path::new(r"\\.\@One\b"), &place.path("to")));
    assert!(claims(&up).share_drive(&claims(&down)) && !claims(&up).share_files(&claims(&down)));
    let on = |server: &str| copy(Path::new(&format!(r"\\.\@{server}\b")), Path::new(&format!(r"\\.\@{server}\to")));
    assert!(!claims(&on("One")).share_drive(&claims(&on("Two"))));
}

#[test]
fn a_sync_and_the_deletion_of_copies_keep_others_off_their_files() {
    let place = Place::new();
    let claims = |task: &Task| claims(task, &place.operations.archives);
    let folder = |name: &str| (place.path(name), None);
    let delete = |name: &str| Task::Delete { items: vec![place.path(name)], forever: false, ask: false };
    let folders = Folders { left: folder("one"), right: folder("two") };
    let sync = claims(&Task::Sync { folders, changes: Vec::new() });
    assert!(["one/a", "two/a"].iter().all(|name| sync.share_files(&claims(&delete(name)))));
    assert!(!sync.share_files(&claims(&delete("three/a"))));

    let copies = vec![(place.path("stays"), vec![place.path("goes")])];
    let copies = claims(&Task::DeleteCopies { copies, forever: false });
    assert!(["stays", "goes"].iter().all(|name| copies.share_files(&claims(&delete(name)))));
    assert!(!copies.share_files(&claims(&delete("other"))));
}
