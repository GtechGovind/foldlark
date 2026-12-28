use std::{path::Path, time::Duration};

use super::*;
use crate::Cancel;

fn claims(writes: &[&str], drives: &[&str]) -> Claims {
    Claims::new([], writes.iter().map(Path::new), drives.iter().map(|drive| drive.to_string()).collect())
}

/// Whether it could begin at once.
fn begins(turn: &Turn) -> bool {
    let asked = std::cell::Cell::new(false);
    turn.wait(&|| asked.replace(true), &|| {})
}

fn joined(turns: &Turns, writes: &[&str], drives: &[&str]) -> Turn {
    let turn = turns.join();
    turn.claim(claims(writes, drives));
    turn
}

#[test]
fn jobs_run_side_by_side_unless_they_share_a_file_or_a_slow_drive() {
    let turns = Turns::default();
    let first = joined(&turns, &[r"C:\a"], &["E"]);
    let (same_file, same_drive) = (joined(&turns, &[r"C:\a\x"], &[]), joined(&turns, &[r"E:\b"], &["E"]));
    let other = joined(&turns, &[r"C:\c"], &[]);
    assert!(begins(&first));
    assert!(begins(&other));
    assert!(!begins(&same_file) && !begins(&same_drive));
    drop(first);
    assert!(begins(&same_file) && begins(&same_drive));
}

#[test]
fn nobody_overtakes_a_job_that_has_not_said_yet_what_it_needs() {
    let turns = Turns::default();
    let (unknown, other) = (turns.join(), joined(&turns, &[r"C:\c"], &[]));
    assert!(!begins(&other));
    unknown.claim(claims(&[r"C:\a"], &[]));
    assert!(begins(&other) && begins(&unknown));
}

#[test]
fn a_waiting_job_can_go_first_but_not_past_one_with_its_files() {
    let turns = Turns::default();
    let running = joined(&turns, &[r"E:\1"], &["E"]);
    assert!(begins(&running));
    let (second, third) = (joined(&turns, &[r"E:\2"], &["E"]), joined(&turns, &[r"E:\3"], &["E"]));
    let same_as_second = joined(&turns, &[r"E:\2\x"], &["E"]);
    third.place().go_first();
    same_as_second.place().go_first();
    drop(running);
    assert!(!begins(&second) && !begins(&same_as_second));
    assert!(begins(&third));
    drop(third);
    assert!(!begins(&same_as_second));
    assert!(begins(&second));
}

#[test]
fn a_paused_job_lends_its_drive_and_gets_it_back() {
    let turns = Turns::default();
    let (first, second) = (joined(&turns, &[r"E:\1"], &["E"]), joined(&turns, &[r"E:\2"], &["E"]));
    let same_file = joined(&turns, &[r"E:\1\x"], &[]);
    assert!(begins(&first) && !first.must_rest());
    first.place().pause(true);
    assert!(first.must_rest());
    assert!(begins(&second));
    // Halfway through a file, nobody else may touch it.
    assert!(!begins(&same_file));
    first.place().pause(false);
    assert!(first.must_rest(), "the other one is still busy with the drive");
    drop(second);
    assert!(!first.must_rest());
    let waiting = joined(&turns, &[r"E:\4"], &[]);
    waiting.place().pause(true);
    assert!(!begins(&waiting));
    waiting.place().pause(false);
    assert!(begins(&waiting));
}

#[test]
fn a_job_that_waits_for_an_answer_blocks_nobody_and_comes_back_last() {
    let turns = Turns::default();
    let asks = joined(&turns, &[r"C:\a"], &[]);
    let other = joined(&turns, &[r"C:\a"], &[]);
    assert!(begins(&asks) && !begins(&other));
    asks.leave();
    assert!(begins(&other));
    asks.come_back();
    assert!(!begins(&asks));
    drop(other);
    assert!(begins(&asks));
}

/// Runs `sleep` on a thread of its own and `wake` once it surely sleeps or is just about to. Says how it ended.
fn woken<T: Send>(sleep: impl FnOnce() -> T + Send, wake: impl FnOnce()) -> T {
    let (sender, ended) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(move || sender.send(sleep()).unwrap());
        assert!(ended.recv_timeout(Duration::from_millis(1)).is_err());
        wake();
        ended.recv_timeout(Duration::from_secs(20)).expect("nobody woke it")
    })
}

#[test]
fn whoever_waits_in_a_full_line_is_woken_by_its_turn_and_by_a_stop() {
    let turns = Turns::default();
    // Again and again, because a missed wake-up shows only when the moments meet.
    for _ in 0..100 {
        let first = joined(&turns, &[r"C:\a"], &[]);
        assert!(begins(&first));
        let (second, third) = (joined(&turns, &[r"C:\a"], &[]), joined(&turns, &[r"C:\a"], &[]));
        let cancel = Cancel::default();
        cancel.on_stop(third.waker());
        assert!(!woken(|| third.wait(&|| cancel.is_stopped(), &|| {}), || cancel.stop()));
        assert!(woken(|| second.wait(&|| false, &|| {}), || drop(first)));
    }
}

#[test]
fn a_paused_job_is_woken_by_resume_by_a_free_drive_and_by_a_stop() {
    let turns = Turns::default();
    for _ in 0..100 {
        let job = joined(&turns, &[r"E:\1"], &["E"]);
        assert!(begins(&job));
        job.place().pause(true);
        assert!(job.must_rest());
        woken(|| job.rest(&|| false), || job.place().pause(false));
        assert!(!job.must_rest());

        job.place().pause(true);
        assert!(job.must_rest());
        let other = joined(&turns, &[r"E:\2"], &["E"]);
        assert!(begins(&other));
        job.place().pause(false);
        woken(|| job.rest(&|| false), || drop(other));
        assert!(!job.must_rest());

        job.place().pause(true);
        let cancel = Cancel::default();
        cancel.on_stop(job.waker());
        woken(|| job.rest(&|| cancel.is_stopped()), || cancel.stop());
    }
}

#[test]
fn a_job_that_is_told_to_wait_can_be_stopped_right_there() {
    let turns = Turns::default();
    let _first = joined(&turns, &[r"C:\a"], &[]);
    let second = joined(&turns, &[r"C:\a"], &[]);
    let cancel = Cancel::default();
    cancel.on_stop(second.waker());
    assert!(!second.wait(&|| cancel.is_stopped(), &|| cancel.stop()));
}
