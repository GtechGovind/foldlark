//! Kills a second copy of this test program while it works, and looks for lost files.
//!
//! Few kills on purpose. Windows lets ten file operations of the whole PC at its list of recent places at a time. One
//! that is killed keeps its turn as long as any program knows that counter, and after ten of them every operation of
//! every program waits 30 seconds. So nothing here may be run in a loop.

use std::{
    collections::HashSet,
    fs,
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

use backend_core::operations::{conflicts::Answer, journal};
use backend_system::operations::list_recycle_bin;

use super::{
    test_place::{Place, all, operations_in},
    *,
};

const CHILD: &str = "EXPLORER_TEST_KILL_FOLDER";
const WITH_BIN: &str = "EXPLORER_TEST_KILL_WITH_BIN";
const FILES: usize = 12;
/// Kills in the middle of a step. Only those can cost one of the ten turns.
const HITS: usize = 2;
/// The other kills came between two steps and cost nothing.
const MOST_KILLS: usize = 30;

/// The text of a file: its own number, then enough bytes that a half written one is noticed.
fn content(number: usize) -> String {
    format!("{number:04}").repeat(32 * 1024)
}

/// Moves and copies the same files back and forth until someone kills it.
fn work_until_killed(root: &Path, bin: bool) {
    let operations = operations_in(root, bin);
    let (from, to, copies) = (root.join("from"), root.join("to"), root.join("copies"));
    let run = |task: Task| {
        let job = operations.start(task).unwrap();
        let mut answer = all(Answer::Replace);
        while let Some(event) = job.next_blocking() {
            if let Event::Ask(question) = event {
                job.reply(answer(&question));
            }
        }
    };
    fs::write(root.join("started"), "").unwrap();
    loop {
        run(Task::Move { items: vec![from.join("tree")], to: to.clone() });
        run(Task::Copy { items: vec![to.join("tree")], to: copies.clone() });
        if bin {
            run(Task::Undo(None));
            run(Task::Undo(None));
            run(Task::Redo(None));
        }
        run(Task::Move { items: vec![to.join("tree")], to: from.clone() });
        run(Task::Rename { item: from.join("tree"), name: "TREE".into() });
        run(Task::Rename { item: from.join("TREE"), name: "tree".into() });
    }
}

/// The numbers of all complete files below `folder`.
fn complete(folder: &Path, found: &mut HashSet<usize>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            complete(&path, found);
        } else {
            found.extend(complete_number(&path));
        }
    }
}

fn complete_number(file: &Path) -> Option<usize> {
    let text = fs::read(file).ok()?;
    let number = std::str::from_utf8(text.get(..4)?).ok()?.parse().ok()?;
    (content(number).as_bytes() == text).then_some(number)
}

/// One killed copy, and how long it worked.
struct Killed {
    place: Place,
    after: Duration,
}

/// Works in a new place until the kill. This side starts no file operation, so that it does not keep the counter alive.
fn kill_once(bin: bool, name: &str) -> Killed {
    let place = if bin { Place::with_bin() } else { Place::new() };
    for number in 0..FILES {
        place.file(&format!("from/tree/{}/{number}.txt", number % 3), &content(number));
    }
    // These are replaced: without a Recycle Bin for good, as the user agreed.
    for number in (0..FILES).step_by(2) {
        place.file(&format!("to/tree/{}/{number}.txt", number % 3), &content(FILES + number));
    }
    place.folder("copies");
    let mut child = Command::new(std::env::current_exe().unwrap());
    let test = format!("operations::kill_tests::{name}");
    child.args(["--include-ignored", "--exact", &test]).env(CHILD, &place.root);
    if bin {
        child.env(WITH_BIN, "1");
    }
    let mut child = child.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    while !place.path("started").exists() {
        assert!(child.try_wait().unwrap().is_none(), "the work ended before it could be killed");
        std::thread::sleep(Duration::from_millis(2));
    }
    let random = u64::from(SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().subsec_nanos());
    let after = Duration::from_micros(random / 100 % 700_000);
    std::thread::sleep(after);
    child.kill().unwrap();
    child.wait().unwrap();
    Killed { place, after }
}

fn look(killed: &Killed, bin: bool, moment: &str) {
    let mut found = HashSet::new();
    complete(&killed.place.root, &mut found);
    let mut wanted: HashSet<usize> = (0..FILES).collect();
    if bin {
        wanted.extend((0..FILES).step_by(2).map(|number| FILES + number));
    }
    if bin && !wanted.is_subset(&found) {
        list_recycle_bin(&|| false, &mut |batch| {
            for item in batch.iter().filter(|item| item.original.starts_with(&killed.place.root)) {
                complete(&item.in_bin, &mut found);
                found.extend(complete_number(&item.in_bin));
            }
        })
        .unwrap();
    }
    let lost: Vec<_> = wanted.difference(&found).collect();
    assert!(lost.is_empty(), "killed after {:?}, {moment}: lost {lost:?}", killed.after);
}

/// Kills until `enough` came in the middle of a step, or until there were `most`.
fn kill_at_random_moments(enough: usize, most: usize, bin: bool, name: &str) {
    if let Some(root) = std::env::var_os(CHILD) {
        return work_until_killed(Path::new(&root), std::env::var_os(WITH_BIN).is_some());
    }
    let mut all_killed = Vec::new();
    let mut hits = 0;
    while hits < enough && all_killed.len() < most {
        let killed = kill_once(bin, name);
        // Only reads the database.
        hits += usize::from(!killed.place.operations.store(journal::cut_off).unwrap().is_empty());
        all_killed.push(killed);
    }
    println!("{hits} of {} kills cut off a step", all_killed.len());
    assert!(hits >= HITS, "too few kills came in the middle of a step");

    // Everything that needs Windows' engine or its Recycle Bin comes after the last kill.
    for mut killed in all_killed {
        look(&killed, bin, "right after");
        killed.place.restart();
        assert!(killed.place.history().damaged_copy.is_none());
        look(&killed, bin, "after looking at cut off steps");
        for _ in 0..3 {
            killed.place.run_with(Task::Undo(None), all(Answer::KeepBoth));
        }
        look(&killed, bin, "after undo");
    }
}

#[test]
fn killed_work_loses_no_file() {
    kill_at_random_moments(HITS, MOST_KILLS, false, "killed_work_loses_no_file");
}

#[test]
fn killed_work_with_a_recycle_bin_loses_no_file() {
    kill_at_random_moments(HITS, MOST_KILLS, true, "killed_work_with_a_recycle_bin_loses_no_file");
}

const BIG_CHILD: &str = "EXPLORER_TEST_KILL_BIG";
const BIG: usize = 400 << 20;

/// Every eight bytes are different, so a wrong piece is noticed.
fn big_content() -> Vec<u8> {
    (0..BIG as u64 / 8).flat_map(u64::to_le_bytes).collect()
}

#[test]
fn a_killed_copy_goes_on_from_where_it_stopped() {
    if let Some(root) = std::env::var_os(BIG_CHILD) {
        let root = Path::new(&root);
        let job =
            operations_in(root, false).start(Task::Copy { items: vec![root.join("big.bin")], to: root.join("to") });
        let job = job.unwrap();
        while let Some(event) = job.next_blocking() {
            if matches!(event, Event::Progress(now) if now.bytes_done > 40 << 20) {
                // The other side kills us now.
                fs::write(root.join("started"), "").unwrap();
                job.pause(true);
            }
        }
        return;
    }
    let mut place = Place::new();
    let content = big_content();
    fs::write(place.path("big.bin"), &content).unwrap();
    place.folder("to");
    let mut child = Command::new(std::env::current_exe().unwrap());
    child.args(["--exact", "operations::kill_tests::a_killed_copy_goes_on_from_where_it_stopped"]);
    let mut child = child.env(BIG_CHILD, &place.root).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    while !place.path("started").exists() {
        assert!(child.try_wait().unwrap().is_none(), "the copy ended before it could be killed");
        std::thread::sleep(Duration::from_millis(2));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(!place.path("to/big.bin").exists(), "a half copied file must not look finished");

    place.restart();
    let history = place.history();
    assert_eq!(history.unfinished, 1);
    let [go_on] = &history.cut_off[..] else { panic!("{:?}", history.cut_off) };
    let job = place.operations.start(go_on.clone()).unwrap();
    let mut first = None;
    let mut summary = None;
    while let Some(event) = job.next_blocking() {
        match event {
            Event::Progress(now) if now.bytes_done > 0 => _ = first.get_or_insert(now.bytes_done),
            Event::Finished(end) => summary = Some(end),
            _ => {}
        }
    }
    let summary = summary.unwrap();
    assert_eq!((summary.done, summary.failed), (1, 0));
    assert!(first.unwrap() >= 40 << 20, "it began again: {first:?}");
    assert!(fs::read(place.path("to/big.bin")).unwrap() == content);
    assert_eq!(fs::read_dir(place.path("to")).unwrap().count(), 1);
    // It is asked only once, and undo knows the finished copy.
    assert!(place.history().cut_off.is_empty());
    place.run_with(Task::Undo(None), all(Answer::KeepBoth));
    assert!(!place.path("to/big.bin").exists() && place.path("big.bin").exists());
}

/// The long run before a release, the only loop here. It has no Recycle Bin, which costs the most turns, but file
/// operations of the whole PC can still be slow until everything that uses the counter is closed.
/// Run with: cargo test -p backend-engine --release -- --ignored killed_work_two_hundred_times
#[test]
#[ignore = "takes many minutes"]
fn killed_work_two_hundred_times_loses_no_file() {
    kill_at_random_moments(200, 200, false, "killed_work_two_hundred_times_loses_no_file");
}
