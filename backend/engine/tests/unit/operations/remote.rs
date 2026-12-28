//! Copies, moves, renames and deletes with a server, as the window starts them.

use std::sync::atomic::Ordering::SeqCst;

use backend_core::operations::{
    Step,
    conflicts::Answer,
    journal::{self, OperationKind},
};

use super::{
    test_place::{Place, all},
    *,
};
use crate::remote::small_server::SmallServer;

fn setup(name: &str) -> (SmallServer, Place) {
    (SmallServer::new(name), Place::new())
}

#[test]
fn files_go_both_ways_and_back() {
    let (small, place) = setup("Both ways");
    place.file("up/a.txt", "a");
    place.file("up/deep/b.txt", "b");
    let ran = place.run(Task::Copy { items: vec![place.path("up"), place.file("c.txt", "c")], to: small.path("") });
    assert_eq!((ran.summary.done, ran.failures), (2, vec![]));
    let there = || small.ftp.state.root.all();
    assert_eq!(there(), ["c.txt", "up/", "up/a.txt", "up/deep/", "up/deep/b.txt"]);

    let to = place.folder("down");
    let ran = place.run(Task::Move { items: vec![small.path("up"), small.path("c.txt")], to });
    assert_eq!((ran.summary.done, ran.failures), (2, vec![]));
    assert!(there().is_empty());
    assert_eq!(place.tree("down"), ["c.txt=c", "up/", "up/a.txt=a", "up/deep/", "up/deep/b.txt=b"]);

    // A move goes back, and once more.
    let ran = place.run(Task::Undo(None));
    assert_eq!((ran.summary.done, ran.failures), (2, vec![]));
    assert_eq!((there().len(), place.tree("down").len()), (5, 0));
    let ran = place.run(Task::Redo(None));
    assert_eq!((ran.summary.done, there().len(), place.tree("down").len()), (2, 0, 5));
}

#[test]
fn new_rename_and_delete() {
    let (small, place) = setup("New");
    let new = |kind| Task::New { inside: small.path(""), name: "New".into(), kind };
    let made = |ran: test_place::Ran| ran.summary.made.unwrap();
    assert_eq!(made(place.run(new(ItemKind::Folder))), small.path("New"));
    assert_eq!(made(place.run(new(ItemKind::Folder))), small.path("New (2)"));
    assert_eq!(made(place.run(new(ItemKind::File))), small.path("New (3)"));
    let rename = |item: &str, name: &str| place.run(Task::Rename { item: small.path(item), name: name.into() });
    assert_eq!(rename("New", "Old").summary.done, 1);
    assert_eq!(small.ftp.state.root.all(), ["New (2)/", "New (3)", "Old/"]);
    assert_eq!(place.run(Task::Undo(None)).summary.done, 1);
    assert_eq!(small.ftp.state.root.all(), ["New (2)/", "New (3)", "New/"]);

    // There is no Recycle Bin, so it asks and says how much.
    small.ftp.state.root.write("New/inside.txt", b"12345");
    let delete = |forever| Task::Delete { items: vec![small.path("New"), small.path("New (3)")], forever, ask: false };
    let ran = place.run_with(delete(false), |_| Reply::No);
    let [Question::Delete(question)] = ran.questions.as_slice() else { panic!("{:?}", ran.questions) };
    assert!(question.permanent && question.no_bin && question.counted_all);
    assert_eq!((question.count, question.bytes), (3, 5));
    assert_eq!(small.ftp.state.root.all().len(), 4);
    let ran = place.run_with(delete(true), |_| Reply::Yes);
    assert_eq!((ran.summary.done, small.ftp.state.root.all()), (2, vec!["New (2)/".to_owned()]));
}

#[test]
fn many_names_change_and_come_back() {
    let (small, place) = setup("Many names");
    let there = &small.ftp.state.root;
    for name in ["a.txt", "b.txt", "c.txt"] {
        there.write(name, name.as_bytes());
    }
    let many = |pairs: &[(&str, &str)]| {
        Task::RenameMany(pairs.iter().map(|(from, to)| (small.path(from), (*to).to_owned())).collect())
    };
    let ran = place.run(many(&[("a.txt", "c.txt")]));
    assert_eq!((ran.summary.done, ran.summary.problem), (0, Some("names_clash")));
    let ran = place.run(many(&[("a.txt", "b.txt"), ("b.txt", "a.txt"), ("c.txt", "d.txt")]));
    assert_eq!((ran.summary.done, ran.failures), (3, vec![]));
    assert_eq!(there.all(), ["a.txt", "b.txt", "d.txt"]);
    let to = place.folder("down");
    place.run(Task::Copy { items: vec![small.path("a.txt")], to });
    assert_eq!(place.tree("down"), ["a.txt=b.txt"]);
    place.run(Task::Undo(None));
    assert_eq!(place.run(Task::Undo(None)).summary.done, 3);
    assert_eq!(there.all(), ["a.txt", "b.txt", "c.txt"]);

    let ran = place.run(Task::Split { item: small.path("a.txt"), size: 1 });
    assert_eq!((ran.summary.done, ran.summary.problem), (0, Some("not_local")));
}

#[test]
fn a_taken_name_is_asked_about() {
    let (small, place) = setup("Taken");
    let there = &small.ftp.state.root;
    there.write("folder/same.txt", b"there");
    there.write("folder/other.txt", b"other");
    // More than a few, so that the folder is listed once for all of them.
    for name in ["same.txt", "1.txt", "2.txt", "3.txt", "4.txt"] {
        place.file(&format!("folder/{name}"), "here!");
    }
    let copy = || Task::Copy { items: vec![place.path("folder")], to: small.path("") };
    let ran = place.run_with(copy(), all(Answer::KeepBoth));
    assert!(matches!(&ran.questions[..], [Question::Conflict { for_good: true, .. }]), "{:?}", ran.questions);
    assert_eq!((ran.summary.done, ran.failures), (5, vec![]));
    let names = ["1.txt", "2.txt", "3.txt", "4.txt", "other.txt", "same (2).txt", "same.txt"];
    assert_eq!(there.all()[1..], names.map(|name| format!("folder/{name}")));
    assert_eq!(there.read("folder/same.txt"), b"there");

    let ran = place.run_with(copy(), all(Answer::Replace));
    assert_eq!((ran.summary.done, ran.failures), (5, vec![]));
    assert_eq!(there.read("folder/same.txt"), b"here!");
    assert_eq!(there.all().len(), 8);

    // Two folders become one, and the empty shell goes.
    place.folder("folder/empty");
    let task = Task::Move { items: vec![small.path("folder")], to: place.path("") };
    let ran = place.run_with(task, all(Answer::Replace));
    assert_eq!((ran.failures, there.all()), (vec![], Vec::<String>::new()));
    assert_eq!(place.read("folder/other.txt"), "other");
}

#[test]
fn a_copy_to_a_server_is_taken_back_only_for_good() {
    let (small, place) = setup("Take back");
    let file = place.file("a.txt", "a");
    place.run(Task::Copy { items: vec![file], to: small.path("") });
    let ran = place.run(Task::Undo(None));
    assert_eq!(ran.failures[0].code, "no_recycle_bin");
    let ran = place.run_with(delete_for_good(&ran.failures).unwrap(), |_| Reply::Yes);
    assert_eq!((ran.summary.done, small.ftp.state.root.all().len()), (1, 0));
}

#[test]
fn a_server_that_says_no_ends_the_job_with_its_reason() {
    let (mut small, place) = setup("Says no");
    small.forget_password();
    small.settings.try_out(|settings| settings.servers[0].user = "somebody".into());
    let items: Vec<_> = (0..20).map(|at| place.file(&format!("{at}.txt"), "x")).collect();
    let copy = |to| Task::Copy { items: items.clone(), to };
    assert_eq!(place.run(copy(small.path(""))).summary.problem, Some("needs_password"));
    assert_eq!(small.logins(), 0);
    assert_eq!(place.run(copy(r"\\.\@Nobody\".into())).summary.problem, Some("unknown_server"));
    let open = place.run(Task::Open(vec![small.path("x")]));
    assert_eq!(open.failures[0].code, "needs_password");
}

#[test]
fn a_cut_off_step_is_only_told_at_the_next_start() {
    let (small, mut place) = setup("Cut off");
    let file = place.file("large.bin", "x");
    // What is planned but never marked looks like a cut.
    let step = Step::Copy { from: file, to: small.path("large.bin"), replace: false };
    let planned = place.operations.store(|store| {
        let operation = journal::begin(store, OperationKind::Copy)?;
        journal::plan(store, operation, &[step])
    });
    planned.unwrap();
    place.restart();
    let history = place.history();
    assert_eq!((history.unfinished, small.logins()), (1, 0));
    assert_eq!(place.history().unfinished, 0);
}

#[test]
fn stopping_leaves_nothing_behind() {
    let (small, place) = setup("Stop");
    let file = place.file("large.bin", &"x".repeat(16 << 20));
    small.ftp.state.is_slow.store(true, SeqCst);
    let job = place.operations.start(Task::Copy { items: vec![file], to: small.path("") }).unwrap();
    while let Some(event) = job.next_blocking() {
        match event {
            Event::Progress(progress) if progress.bytes_done > 0 => job.stop(),
            Event::Finished(summary) => assert!(summary.cancelled && summary.done == 0, "{summary:?}"),
            _ => {}
        }
    }
    assert!(small.ftp.state.root.all().is_empty());
}

#[test]
fn a_paused_copy_to_a_server_stands_still_and_goes_on() {
    let (small, place) = setup("Pause");
    let text = "x".repeat(64 << 20);
    let file = place.file("large.bin", &text);
    small.ftp.state.is_slow.store(true, SeqCst);
    let job = place.operations.start(Task::Copy { items: vec![file], to: small.path("") }).unwrap();
    while !matches!(job.next_blocking(), Some(Event::Progress(now)) if now.bytes_done > 0) {}
    job.pause(true);
    // The plugin hears of it a moment later.
    std::thread::sleep(Duration::from_millis(500));
    // Without the break it would be done long before.
    small.ftp.state.is_slow.store(false, SeqCst);
    std::thread::sleep(Duration::from_secs(1));
    assert!(!small.ftp.state.root.all().contains(&"large.bin".to_owned()));
    job.pause(false);
    let last = std::iter::from_fn(|| job.next_blocking()).last();
    assert!(matches!(last, Some(Event::Finished(Summary { done: 1, failed: 0, .. }))), "{last:?}");
    assert!(small.ftp.state.root.read("large.bin") == text.as_bytes());
}

#[test]
fn a_copy_to_a_server_that_was_cut_off_can_go_on() {
    let (small, mut place) = setup("Go on");
    let file = place.file("a.txt", "a");
    let step = Step::Copy { from: file.clone(), to: small.path("a.txt"), replace: false };
    let planned = place.operations.store(|store| {
        let operation = journal::begin(store, OperationKind::Copy)?;
        journal::plan(store, operation, &[step])
    });
    planned.unwrap();
    place.restart();
    let [again] = &place.history().cut_off[..] else { panic!("nothing to go on with") };
    assert_eq!(*again, Task::Again { items: vec![(file, small.path("a.txt"))], moving: false });
    assert_eq!(place.run(again.clone()).summary.done, 1);
    assert_eq!(small.ftp.state.root.read("a.txt"), b"a");
}

#[test]
fn copied_content_arrives_and_links_are_refused() {
    let (small, place) = setup("Content");
    let content = b"some words".as_slice().into();
    let made = place.run(Task::Save { inside: small.path(""), name: "Text.txt".into(), content }).summary.made;
    assert_eq!(made, Some(small.path("Text.txt")));
    assert_eq!(small.ftp.state.root.read("Text.txt"), b"some words");
    let file = place.file("a.txt", "a");
    let kind = LinkKind::Shortcut;
    let ran = place.run(Task::Link { items: vec![file.clone()], to: small.path(""), kind });
    assert_eq!((ran.summary.done, ran.summary.problem), (0, Some("not_supported")));
    let ran = place.run(Task::Link { items: vec![small.path("Text.txt")], to: place.folder("to"), kind });
    assert_eq!((ran.summary.done, ran.summary.problem), (0, Some("not_supported")));
    let ran = place.run(Task::Gather { items: vec![small.path("Text.txt")], name: "New".into() });
    assert_eq!((ran.summary.done, ran.summary.problem), (0, Some("not_supported")));
    assert_eq!(small.ftp.state.root.all(), ["Text.txt"]);
    assert!(file.exists() && place.tree("to").is_empty());
}

#[test]
fn a_busy_file_is_told_before_a_big_copy_to_a_server() {
    use std::os::windows::fs::OpenOptionsExt;
    let (small, place) = setup("Trouble");
    let items: Vec<_> = (0..500).map(|at| place.file(&format!("from/{at}.txt"), "x")).collect();
    let _busy = std::fs::File::options().read(true).share_mode(0).open(&items[7]).unwrap();
    let ran = place.run_with(Task::Copy { items, to: small.path("") }, |_| Reply::No);
    let [Question::Trouble(trouble)] = &ran.questions[..] else { panic!("{:?}", ran.questions) };
    assert_eq!((trouble.items.len(), trouble.items[0].code), (1, "in_use"));
    assert!(small.ftp.state.root.all().is_empty());
}
