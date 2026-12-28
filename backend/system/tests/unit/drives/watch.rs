use super::*;
use std::{
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};

/// No real drive is touched: the news goes only to the window made here, and says nothing changed.
#[test]
fn news_wakes_it_and_a_stop_ends_it() {
    let window = HiddenWindow::new().unwrap();
    assert_ne!(window.shell, 0, "the shell tells about network drives");
    let stop = Signal::new().unwrap();
    // SAFETY: the window lives, and the message carries no pointers.
    unsafe { PostMessageW(Some(window.window), WM_DEVICECHANGE, Default::default(), Default::default()).unwrap() };
    assert!(window.wait(&stop));
    stop.set();
    assert!(!window.wait(&stop));
}

/// One test, because the news of an unlocked drive goes to all who watch.
#[test]
fn it_tells_once_at_the_start_and_then_sleeps_until_a_drive_was_unlocked() {
    let stop = Signal::new().unwrap();
    let told = AtomicU32::new(0);
    let count = || told.load(Ordering::Relaxed);
    let wait_for = |wanted| {
        let started = Instant::now();
        while count() < wanted && started.elapsed() < Duration::from_secs(20) {
            thread::sleep(Duration::from_millis(5));
        }
    };
    let seen = thread::scope(|scope| {
        scope.spawn(|| {
            watch_drives(&stop, &mut || _ = told.fetch_add(1, Ordering::Relaxed));
        });
        wait_for(1);
        thread::sleep(Duration::from_millis(100));
        let quiet = count();
        look_again();
        wait_for(2);
        stop.set();
        quiet
    });
    assert_eq!((seen, count()), (1, 2));
}
