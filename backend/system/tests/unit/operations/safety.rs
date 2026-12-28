//! Proves that stopping, failing or killing a job loses nothing.

use std::{
    fs::{self, File},
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
    time::{Duration, Instant},
};

use super::{
    tests::{Temp, copy_by_windows, done, reasons, run_all, to},
    *,
};

#[test]
fn cancel_is_quick_and_leaves_no_half_written_file() {
    let temp = Temp::new();
    let big = temp.path("big.bin");
    File::create(&big).unwrap().set_len(3 << 30).unwrap();
    let (first, copy) = (temp.file("small.txt", "small"), temp.path("copy.bin"));
    let (small_copy, other) = (temp.path("small copy.txt"), temp.path("other.txt"));
    let list = [to(&first, &small_copy, false), to(&big, &copy, false), to(&first, &other, false)];

    let asked = std::cell::Cell::new(None);
    let outcomes = run(Work::Copy(&list), &|| asked.get().is_some(), &mut |progress| {
        if progress.bytes_done > 1 << 20 && progress.bytes_done < progress.bytes_total && asked.get().is_none() {
            assert_eq!(progress.items_total, 3);
            asked.set(Some(Instant::now()));
        }
    })
    .unwrap();
    let waited = asked.get().expect("the copy ended before it could be stopped").elapsed();
    assert!(waited < Duration::from_secs(1), "{waited:?}");
    assert_eq!(outcomes[0], done(&small_copy));
    assert_eq!(outcomes[1].failed, Some(OperationError::Cancelled));
    // Several files are copied at once, so this one may have been quicker than the stop.
    assert_eq!(outcomes[2].failed.is_none(), other.exists());
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 3 + usize::from(other.exists()));
    assert!(!copy.exists() && big.exists());
}

#[test]
fn a_file_that_should_be_replaced_survives_a_cancel_and_a_failure() {
    let temp = Temp::new();
    let big = temp.path("big.bin");
    File::create(&big).unwrap().set_len(3 << 30).unwrap();
    let (old, new) = (temp.file("to/old.txt", "old"), temp.file("new.txt", "new"));
    let started = std::cell::Cell::new(false);
    let outcomes = run(Work::Copy(&[to(&big, &old, true)]), &|| started.get(), &mut |progress| {
        started.set(progress.bytes_done > 0);
    })
    .unwrap();
    assert_eq!(reasons(&outcomes), [Some(OperationError::Cancelled)]);
    assert_eq!(fs::read_to_string(&old).unwrap(), "old");

    let lock = File::options().read(true).share_mode(1).open(&old).unwrap();
    let work = [to(&new, &old, true)];
    assert_eq!(run_all(Work::Copy(&work)), [Outcome { now_at: None, failed: Some(OperationError::InUse) }]);
    assert_eq!(run_all(Work::Move(&work)), [Outcome { now_at: None, failed: Some(OperationError::InUse) }]);
    assert_eq!(fs::read_to_string(&old).unwrap(), "old");
    assert_eq!(fs::read_to_string(&new).unwrap(), "new");
    drop(lock);
    let mut rights = fs::metadata(&old).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&old, rights).unwrap();
    assert_eq!(fs::read_dir(temp.path("to")).unwrap().count(), 1);

    assert_eq!(run_all(Work::Move(&work)), [done(&old)]);
    assert_eq!(fs::read_to_string(&old).unwrap(), "new");
    assert!(!new.exists());
    assert_eq!(fs::read_dir(temp.path("to")).unwrap().count(), 1);
}

#[test]
fn what_a_killed_job_left_behind_does_not_block_the_next_one() {
    let temp = Temp::new();
    let (new, old) = (temp.file("new.txt", "new"), temp.file("to/old.txt", "old"));
    let left = temp.file(&format!("to/~{}-0.tmp", std::process::id()), "left");
    assert_eq!(run_all(Work::Copy(&[to(&new, &old, true)])), [done(&old)]);
    assert_eq!(fs::read_to_string(&old).unwrap(), "new");
    assert_eq!(fs::read_to_string(&left).unwrap(), "left");
}

/// Stops at many different moments, because Windows only sometimes says that a folder was cut off.
#[test]
fn a_folder_that_was_cut_off_is_never_called_done() {
    let temp = Temp::new();
    let from = temp.path("from");
    for number in 0..60 {
        temp.file(&format!("from/{}/{number}.txt", number % 3), "x");
    }
    let transfer = |copy: &Path| [to(&from, copy, false)];
    let mut cut_off = 0;
    for moment in (60..300).step_by(12) {
        let copy = temp.path(&format!("copy {moment}"));
        let asked = std::cell::Cell::new(0);
        let stopped = || asked.replace(asked.get() + 1) >= moment;
        let copied = copy_by_windows(&transfer(&copy), &stopped);
        let there = (0..60).filter(|number| copy.join(format!("{}/{number}.txt", number % 3)).exists()).count();
        assert!(copied[0].failed.is_some() || there == 60, "only {there} files at {moment}");

        run_all(Work::Copy(&transfer(&temp.path("again"))));
        asked.set(0);
        let deleted = run(Work::Delete(&[temp.path("again")]), &stopped, &mut |_| {}).unwrap();
        let gone = !temp.path("again").exists();
        assert_eq!(deleted[0].failed.is_none(), gone, "deleting at {moment}");
        cut_off += usize::from((1..60).contains(&there));
        let _ = fs::remove_dir_all(temp.path("again"));
    }
    assert!(cut_off > 0, "no stop came at the right moment");
}

/// Runs this test program a second time, and kills that copy while it works.
#[test]
fn a_killed_job_keeps_every_original() {
    const CHILD: &str = "EXPLORER_TEST_KILL_FOLDER";
    if let Some(folder) = std::env::var_os(CHILD) {
        let folder = PathBuf::from(folder);
        run_all(Work::Copy(&[to(&folder.join("big.bin"), &folder.join("to/old.txt"), true)]));
        return;
    }
    let temp = Temp::new();
    let (big, old) = (temp.path("big.bin"), temp.file("to/old.txt", "old"));
    File::create(&big).unwrap().set_len(3 << 30).unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "operations::tests_safety::a_killed_job_keeps_every_original"])
        .env(CHILD, &temp.0)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    // The second entry is the new file under its temporary name.
    while fs::read_dir(temp.path("to")).unwrap().count() < 2 {
        assert!(child.try_wait().unwrap().is_none(), "the copy ended before it could be killed");
        std::thread::sleep(Duration::from_millis(5));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(fs::read_to_string(&old).unwrap(), "old");
    assert_eq!(fs::metadata(&big).unwrap().len(), 3 << 30);
}
