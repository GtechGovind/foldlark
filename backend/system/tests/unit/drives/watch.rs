use super::*;
use std::{thread, time::Duration};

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

#[test]
fn it_tells_once_at_the_start_and_then_sleeps() {
    let stop = Signal::new().unwrap();
    let mut told = 0;
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(100));
            stop.set();
        });
        watch_drives(&stop, &mut || told += 1);
    });
    assert_eq!(told, 1);
}
