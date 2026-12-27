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
