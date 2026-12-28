use std::{
    cell::Cell,
    sync::mpsc::channel,
    thread,
    time::{Duration, Instant},
};

use super::*;

const LONG: Duration = Duration::from_secs(20);

fn paused() -> Signals<'static> {
    Signals { paused: &|| true, ..Signals::NONE }
}

fn wait_until(what: &dyn Fn() -> bool) {
    let started = Instant::now();
    while !what() {
        assert!(started.elapsed() < LONG);
        thread::yield_now();
    }
}

#[test]
fn threads_stand_still_together_and_none_misses_that_they_may_go_on() {
    let gate = Gate::default();
    let passed = Mutex::new(0);
    // Again and again, because a missed wake-up shows only when the moments meet.
    for round in 1..=300 {
        gate.follow(paused());
        thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| gate.work(|| *passed.lock().unwrap() += usize::from(gate.pass())));
            }
            if round % 2 == 0 {
                wait_until(&|| gate.lock().still == 4);
                assert!(gate.is_still());
                assert_eq!(*passed.lock().unwrap(), (round - 1) * 4);
            }
            gate.follow(Signals::NONE);
        });
        assert!(!gate.is_still());
        assert_eq!(*passed.lock().unwrap(), round * 4);
    }
}

#[test]
fn a_stop_wakes_what_stands_still() {
    let gate = Gate::default();
    gate.follow(paused());
    let (passed, ended) = channel();
    thread::scope(|scope| {
        scope.spawn(|| gate.work(|| passed.send(gate.pass()).unwrap()));
        wait_until(&|| gate.is_still());
        // Still paused, and stopped all the same.
        gate.follow(Signals { stopped: &|| true, ..paused() });
        assert_eq!(ended.recv_timeout(LONG), Ok(false));
    });
    assert!(!gate.pass());
}

#[test]
fn a_thread_that_still_works_keeps_the_others_from_being_called_still() {
    let gate = Gate::default();
    gate.follow(paused());
    thread::scope(|scope| {
        gate.work(|| {
            scope.spawn(|| gate.work(|| _ = gate.pass()));
            wait_until(&|| gate.lock().still == 1);
            assert!(!gate.is_still());
        });
        assert!(gate.is_still());
        gate.stop();
    });
}

#[test]
fn the_callers_own_thread_stands_still_where_it_is() {
    let gate = Gate::default();
    let rested = Cell::new(false);
    gate.follow_here(Signals { paused: &|| !rested.get(), rest: &|| rested.set(true), ..Signals::NONE });
    assert!(rested.get() && gate.pass());
    gate.follow_here(Signals { stopped: &|| true, ..paused() });
    assert!(!gate.pass());
}
