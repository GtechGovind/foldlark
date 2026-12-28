use super::*;
use std::{sync::mpsc, time::Duration};

#[test]
fn results_arrive_in_order_and_then_end() {
    let running = Running::start("test", |events, _| {
        for number in 0..200 {
            events.send(number);
        }
    })
    .unwrap();
    let all: Vec<i32> = std::iter::from_fn(|| running.next_blocking()).collect();
    assert_eq!(all, (0..200).collect::<Vec<_>>());
}

#[test]
fn dropping_the_job_stops_the_worker() {
    let (stopped, wait) = mpsc::channel();
    let running = Running::<()>::start("test", move |_, cancel| {
        while !cancel.is_stopped() {
            thread::sleep(Duration::from_millis(1));
        }
        stopped.send(()).unwrap();
    })
    .unwrap();
    drop(running);
    assert!(wait.recv_timeout(Duration::from_secs(2)).is_ok());
}

#[test]
fn a_sleeping_worker_is_woken_also_when_it_asks_too_late() {
    let cancel = Cancel::default();
    let signal = cancel.signal().unwrap();
    assert!(!signal.is_set());
    cancel.stop();
    assert!(signal.is_set());
    let late = Cancel::default();
    late.stop();
    assert!(late.signal().unwrap().is_set());
}

#[test]
fn a_stop_calls_every_wake_also_when_it_was_said_too_late() {
    let cancel = Cancel::default();
    let (calls, called) = mpsc::channel();
    let wake = |name: &'static str| {
        let calls = calls.clone();
        move || calls.send(name).unwrap()
    };
    cancel.on_stop(wake("one"));
    cancel.on_stop(wake("two"));
    assert!(called.try_recv().is_err());
    cancel.stop();
    cancel.on_stop(wake("late"));
    assert_eq!(called.try_iter().collect::<Vec<_>>(), ["one", "two", "late"]);
}
