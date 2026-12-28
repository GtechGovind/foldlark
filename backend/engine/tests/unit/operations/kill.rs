//! Kills a second copy of this test program while it works, again and again, and looks for lost files.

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

fn kill_at_random_moments(rounds: usize, bin: bool, name: &str) {
    if let Some(root) = std::env::var_os(CHILD) {
        return work_until_killed(Path::new(&root), std::env::var_os(WITH_BIN).is_some());
    }
    let mut hit = 0;
    for round in 0..rounds {
        let mut place = if bin { Place::with_bin() } else { Place::new() };
        for number in 0..FILES {
            place.file(&format!("from/tree/{}/{number}.txt", number % 3), &content(number));
        }
        // These are replaced: without a Recycle Bin for good, as the user agreed.
        for number in (0..FILES).step_by(2) {
            place.file(&format!("to/tree/{}/{number}.txt", number % 3), &content(FILES + number));
        }
        place.folder("copies");
        let mut child = Command::new(std::env::current_exe().unwrap());
        child
            .args(["--include-ignored", "--exact", &format!("operations::kill_tests::{name}")])
            .env(CHILD, &place.root);
        if bin {
            child.env(WITH_BIN, "1");
        }
        let mut child = child.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        while !place.path("started").exists() {
            assert!(child.try_wait().unwrap().is_none(), "the work ended before it could be killed");
            std::thread::sleep(Duration::from_millis(2));
        }
        let random = u64::from(SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().subsec_nanos());
        let wait = Duration::from_micros(random / 100 % 700_000);
        std::thread::sleep(wait);
        child.kill().unwrap();
        child.wait().unwrap();

        let look = |place: &Place, moment: &str| {
            let mut found = HashSet::new();
            complete(&place.root, &mut found);
            let mut wanted: HashSet<usize> = (0..FILES).collect();
            if bin {
                wanted.extend((0..FILES).step_by(2).map(|number| FILES + number));
            }
            if bin && !wanted.is_subset(&found) {
                list_recycle_bin(&|| false, &mut |batch| {
                    for item in batch.iter().filter(|item| item.original.starts_with(&place.root)) {
                        complete(&item.in_bin, &mut found);
                        found.extend(complete_number(&item.in_bin));
                    }
                })
                .unwrap();
            }
            let lost: Vec<_> = wanted.difference(&found).collect();
            assert!(lost.is_empty(), "round {round}, killed after {wait:?}, {moment}: lost {lost:?}");
        };
        look(&place, "right after");
        place.restart();
        hit += usize::from(!place.operations.store(journal::cut_off).unwrap().is_empty());
        assert!(place.history().damaged_copy.is_none());
        look(&place, "after looking at cut off steps");
        for _ in 0..3 {
            place.run_with(Task::Undo(None), all(Answer::KeepBoth));
        }
        look(&place, "after undo");
    }
    println!("{hit} of {rounds} kills cut off a step");
    assert!(hit > rounds / 4, "only {hit} of {rounds} kills came in the middle of a step");
}

#[test]
fn killed_work_loses_no_file() {
    kill_at_random_moments(30, false, "killed_work_loses_no_file");
}

#[test]
fn killed_work_with_a_recycle_bin_loses_no_file() {
    kill_at_random_moments(26, true, "killed_work_with_a_recycle_bin_loses_no_file");
}

/// The long run before a release. It has no Recycle Bin, because so many kills in the middle of its work make Windows
/// slow for everybody. Run with: cargo test -p backend-engine --release -- --ignored killed_work_two_hundred_times
#[test]
#[ignore = "takes many minutes"]
fn killed_work_two_hundred_times_loses_no_file() {
    kill_at_random_moments(200, false, "killed_work_two_hundred_times_loses_no_file");
}
