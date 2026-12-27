//! No key is pressed here, and no window is shown. The keys are ones that no keyboard has.

use std::{sync::mpsc::channel, thread, time::Duration};

use windows::Win32::{
    Foundation::WPARAM,
    System::{
        Threading::{GetCurrentThread, GetCurrentThreadId},
        WindowsProgramming::QueryThreadCycleTime,
    },
};

use super::*;

const NOBODY: Hotkey = Hotkey { ctrl: true, alt: true, shift: true, windows: false, key: VK_F22.0 };

#[test]
fn a_press_is_heard_once_and_the_keys_are_given_back() {
    let stop = Signal::new().unwrap();
    let (ready, thread_of) = channel();
    let (pressed, presses) = channel();
    thread::scope(|scope| {
        let following = scope.spawn(|| {
            let cycles = || {
                let mut cycles = 0;
                // SAFETY: `cycles` outlives the call.
                unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut cycles).unwrap() };
                cycles
            };
            let mut before = 0;
            let result = follow_hotkey(
                NOBODY,
                &stop,
                &mut || {
                    // SAFETY: this only asks.
                    ready.send(unsafe { GetCurrentThreadId() }).unwrap();
                    before = cycles();
                },
                &mut || pressed.send(()).unwrap(),
            );
            (result, cycles() - before)
        });
        let thread = thread_of.recv().unwrap();
        // Another app that wants the same keys.
        let other = scope.spawn(|| follow_hotkey(NOBODY, &stop, &mut || panic!("it got them"), &mut || ()));
        assert_eq!(other.join().unwrap(), Err(HotkeyError::Taken));
        // What Windows sends when the keys are pressed, but only to this one thread.
        // SAFETY: the thread runs until `stop` is set, and the message carries no pointers.
        unsafe { PostThreadMessageW(thread, WM_HOTKEY, WPARAM(1), LPARAM(0)) }.unwrap();
        presses.recv_timeout(Duration::from_secs(5)).unwrap();
        thread::sleep(Duration::from_millis(500));
        assert!(presses.try_recv().is_err());
        stop.set();
        let (result, cycles) = following.join().unwrap();
        assert_eq!(result, Ok(()));
        // Half a second of work would be a thousand million and more.
        assert!(cycles < 20_000_000, "it did not sleep: {cycles}");
    });
    // They are free again.
    let stop = Signal::new().unwrap();
    assert_eq!(follow_hotkey(NOBODY, &stop, &mut || stop.set(), &mut || ()), Ok(()));
}

#[test]
fn a_program_without_a_window_is_told_the_screen_in_use() {
    let Summoned::NoWindow(screen) = show_or_hide(&mut 0) else { panic!("tests have no window") };
    assert!(room(HMONITOR(screen as _)).is_some());
}

#[test]
fn a_window_keeps_its_place_on_another_screen() {
    let rect = |left, top, right, bottom| RECT { left, top, right, bottom };
    let (large, small) = (rect(0, 0, 2560, 1400), rect(-1280, 100, 0, 820));
    assert_eq!(moved(rect(100, 50, 900, 650), large, small), rect(-1180, 150, -380, 750));
    // Too far to the right, and then too large.
    assert_eq!(moved(rect(1700, 900, 2500, 1300), large, small), rect(-800, 420, 0, 820));
    assert_eq!(moved(rect(0, 0, 2560, 1400), large, small), small);
}
