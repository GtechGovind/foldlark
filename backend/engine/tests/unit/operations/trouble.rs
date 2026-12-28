//! Busy files, cancelled work, and a history that cannot be saved.

use std::{
    fs::{self, File},
    os::windows::fs::OpenOptionsExt,
};

use backend_core::operations::{Step, journal::OperationKind};
use backend_system::operations::{OperationError, Outcome};

use super::{test_place::Place, *};

#[test]
fn a_file_in_use_is_listed_the_rest_goes_on_and_retry_does_only_that_one() {
    let place = Place::new();
    let items = vec![place.file("from/a.txt", "a"), place.file("from/busy.txt", "busy")];
    let task = Task::Move { items: items.clone(), to: place.folder("to") };
    let lock = File::options().read(true).share_mode(0).open(&items[1]).unwrap();
    let ran = place.run(task.clone());
    assert_eq!((ran.summary.done, ran.failures[0].code), (1, "in_use"));
    assert_eq!(place.tree("to"), ["a.txt=a"]);
    drop(lock);
    let again = retry(&task, &ran.failures).unwrap();
    assert_eq!(again, Task::Again { items: vec![(items[1].clone(), place.path("to/busy.txt"))], moving: true });
    assert_eq!(place.run(again).summary.done, 1);
    assert_eq!(place.tree("to"), ["a.txt=a", "busy.txt=busy"]);
}

#[test]
fn one_busy_file_does_not_stop_a_copy_or_a_delete() {
    for (bin, forever) in [(false, true), (true, false)] {
        let place = if bin { Place::with_bin() } else { Place::new() };
        let items: Vec<_> = ["a", "b", "c", "d"].iter().map(|name| place.file(&format!("from/{name}"), name)).collect();
        let lock = File::options().read(true).share_mode(0).open(&items[1]).unwrap();
        let copied = place.run(Task::Copy { items: items.clone(), to: place.folder("to") });
        assert_eq!((copied.summary.done, copied.failures[0].code), (3, "in_use"));
        let ran = place.run_with(Task::Delete { items, forever, ask: false }, |_| Reply::Yes);
        assert_eq!((ran.summary.done, ran.failures.len(), ran.failures[0].code), (3, 1, "in_use"));
        drop(lock);
        assert_eq!((place.tree("from"), place.tree("to").len()), (vec!["b=b".to_string()], 3));
    }
}

/// Happens only between two drives, so the answer of Windows is made up here.
#[test]
fn a_moved_file_that_cannot_replace_a_busy_one_gets_a_name_the_user_finds() {
    let place = Place::new();
    let (from, to) = (place.path("a.txt"), place.file("to/a.txt", "busy"));
    let waiting = place.file("to/~12-0.tmp", "the only copy");
    let operations = place.operations.clone();
    let running = Running::start("test", move |events, cancel| {
        let (_replies, inbox) = channel();
        let talk = Talk::new(events, cancel, Cancel::default(), inbox);
        let mut worker = Worker::new(&operations, &talk, operations.turns.join(), Care::default());
        worker.begin(OperationKind::Move);
        let step = Step::Move { from, to, replace: true };
        let id = worker.plan(std::slice::from_ref(&step)).unwrap()[0];
        let outcome = Outcome { now_at: Some(waiting), failed: Some(OperationError::InUse) };
        let mut not_done = Vec::new();
        worker.summary.problem = worker.settle_step(id, &step, outcome, true, &mut not_done).err();
        worker.forget(&not_done);
        talk.tell(Event::Finished(worker.summary));
    });
    let Some(Event::Finished(summary)) = running.unwrap().next_blocking() else { panic!() };
    assert_eq!(summary.problem, Some(work::KEPT_BOTH));
    assert_eq!(place.tree("to"), ["a (2).txt=the only copy", "a.txt=busy"]);
    assert_eq!(place.run(Task::Undo(None)).summary.done, 1);
    assert_eq!(place.read("a.txt"), "the only copy");
}

/// Nobody can fill a disk for a test, so the answer of Windows is made up here too.
#[test]
fn a_full_disk_is_told_and_keeps_every_original() {
    for moving in [false, true] {
        let place = Place::new();
        let (from, to) = (place.file("a.txt", "a"), place.path("to/a.txt"));
        let operations = place.operations.clone();
        let step =
            if moving { Step::Move { from, to, replace: false } } else { Step::Copy { from, to, replace: false } };
        let running = Running::start("test", move |events, cancel| {
            let (_replies, inbox) = channel();
            let talk = Talk::new(events, cancel, Cancel::default(), inbox);
            let mut worker = Worker::new(&operations, &talk, operations.turns.join(), Care::default());
            worker.begin(if moving { OperationKind::Move } else { OperationKind::Copy });
            let id = worker.plan(std::slice::from_ref(&step)).unwrap()[0];
            let outcome = Outcome { now_at: None, failed: Some(OperationError::DiskFull) };
            let mut not_done = Vec::new();
            worker.summary.problem = worker.settle_step(id, &step, outcome, true, &mut not_done).err();
            assert_eq!(not_done, [id]);
            worker.forget(&not_done);
            talk.tell(Event::Finished(worker.summary));
        });
        let Some(Event::Finished(summary)) = running.unwrap().next_blocking() else { panic!() };
        assert_eq!((summary.problem, summary.done), (Some("disk_full"), 0));
        assert_eq!(place.read("a.txt"), "a");
    }
}

#[test]
fn stop_is_quick_leaves_no_half_file_and_still_says_how_it_ended() {
    let place = Place::new();
    let big = place.path("big.bin");
    File::create(&big).unwrap().set_len(3 << 30).unwrap();
    let job = place.operations.start(Task::Copy { items: vec![big], to: place.folder("to") }).unwrap();
    loop {
        match job.next_blocking().unwrap() {
            Event::Progress(progress) if progress.bytes_done > 0 => break,
            Event::Finished(_) => panic!("the copy ended before it could be stopped"),
            _ => {}
        }
    }
    let asked = std::time::Instant::now();
    job.stop();
    let last = std::iter::from_fn(|| job.next_blocking()).last();
    // Mostly the time to throw away the begun file, which is a few seconds on a slow shared disk.
    assert!(asked.elapsed() < Duration::from_secs(10), "{:?}", asked.elapsed());
    assert!(matches!(last, Some(Event::Finished(Summary { cancelled: true, done: 0, .. }))));
    assert!(place.tree("to").is_empty());
    assert!(place.history().entries.is_empty());
}

#[test]
fn nothing_is_done_when_the_history_cannot_be_saved() {
    let place = Place::new();
    // A folder in the place of the database.
    fs::create_dir_all(place.path("data/app.db/x")).unwrap();
    let file = place.file("a.txt", "a");
    let ran = place.run(Task::Move { items: vec![file.clone()], to: place.folder("to") });
    assert!(ran.summary.problem.is_some());
    assert!(file.exists() && place.tree("to").is_empty());
}

#[test]
fn a_damaged_history_is_kept_aside_and_told_once() {
    let place = Place::new();
    place.file("data/app.db", &"this is not a database ".repeat(500));
    assert!(place.history().damaged_copy.unwrap().exists());
    assert_eq!(place.history().damaged_copy, None);
}
