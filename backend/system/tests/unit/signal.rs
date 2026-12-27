use super::*;
use std::time::Instant;

#[test]
fn a_signal_wakes_a_waiting_thread_and_stays_set() {
    let signal = Signal::new().unwrap();
    assert!(!signal.is_set() && !signal.wait(Duration::from_millis(1)));
    let started = Instant::now();
    thread::scope(|scope| {
        scope.spawn(|| signal.set());
        assert!(signal.wait(Duration::from_secs(10)));
    });
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(signal.is_set() && signal.is_set());
}

#[test]
fn the_first_of_several_is_told() {
    let signals = [(); 3].map(|()| Signal::new().unwrap());
    let handles = signals.each_ref().map(Signal::handle);
    assert_eq!(wait_any(&handles, Some(Duration::ZERO)), None);
    signals[2].set();
    assert_eq!(wait_any(&handles, None), Some(2));
    signals[1].set();
    assert_eq!(wait_any(&handles, None), Some(1));
}
